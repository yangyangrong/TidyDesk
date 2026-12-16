//! 变量替换引擎（方案 4.4）。
//!
//! - 作用域优先级：Local > Environment > Collection > Global。
//! - 语法 {{key}}；未定义变量不静默替换为空，而是收集起来在发送前报错。
//! - 替换发生在请求发送前，原始配置保持不变（调用方拿到的仍是原 RequestConfig 的引用）。

use super::models::{RequestConfig, VarScope, Variable};
use std::collections::HashMap;

/// 合并后的变量表：key -> (value, is_secret)。高优先级覆盖低优先级。
#[derive(Debug, Clone, Default)]
pub struct VariableSet {
    values: HashMap<String, (String, bool)>,
}

/// 从各作用域加载并合并变量。
///
/// - global: 所有 scope_type=global 且 enabled 的变量
/// - collection_id: 该集合的变量
/// - environment_id: 当前激活环境的变量（空则不加载）
/// - locals: 单次请求运行时变量（最高优先级）
pub fn build_variable_set(
    all: &[Variable],
    collection_id: Option<&str>,
    environment_id: Option<&str>,
    locals: &[(String, String)],
) -> VariableSet {
    let mut values: HashMap<String, (String, bool, u8)> = HashMap::new();

    let mut insert = |v: &Variable| {
        if !v.enabled || v.key.trim().is_empty() {
            return;
        }
        let scope = VarScope::parse(&v.scope_type);
        let priority = scope.priority();
        let entry = values.entry(v.key.clone());
        // 仅当新变量优先级 >= 已存在时才覆盖（同级后写覆盖先写）。
        let replace = match entry {
            std::collections::hash_map::Entry::Occupied(existing) => {
                priority >= existing.get().2
            }
            std::collections::hash_map::Entry::Vacant(_) => true,
        };
        if replace {
            values.insert(v.key.clone(), (v.value.clone(), v.is_secret, priority));
        }
    };

    for v in all {
        let scope = VarScope::parse(&v.scope_type);
        match scope {
            VarScope::Global => insert(v),
            VarScope::Collection => {
                if Some(v.scope_id.as_str()) == collection_id {
                    insert(v);
                }
            }
            VarScope::Environment => {
                if Some(v.scope_id.as_str()) == environment_id {
                    insert(v);
                }
            }
            VarScope::Local => {} // local 由 locals 参数提供，不从库里读
        }
    }
    for (key, value) in locals {
        if key.trim().is_empty() {
            continue;
        }
        values.insert(key.clone(), (value.clone(), false, VarScope::Local.priority()));
    }

    let values = values.into_iter()
        .map(|(k, (v, s, _))| (k, (v, s)))
        .collect();
    VariableSet { values }
}

impl VariableSet {
    /// 替换文本里的 {{key}}，返回（替换后的文本，缺失的变量名列表）。
    pub fn replace(&self, text: &str) -> (String, Vec<String>) {
        let mut result = String::with_capacity(text.len());
        let mut missing: Vec<String> = Vec::new();
        let bytes = text.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if i + 1 < bytes.len() && bytes[i] == b'{' && bytes[i + 1] == b'{' {
                if let Some(close_rel) = text[i + 2..].find("}}") {
                    let key = &text[i + 2..i + 2 + close_rel];
                    let key_trim = key.trim();
                    if let Some((value, _)) = self.values.get(key_trim) {
                        result.push_str(value);
                    } else {
                        if !missing.iter().any(|m| m == key_trim) {
                            missing.push(key_trim.to_string());
                        }
                        // 保留原样，让用户在报错信息里看到是哪个占位符。
                        result.push_str("{{");
                        result.push_str(key);
                        result.push_str("}}");
                    }
                    i = i + 2 + close_rel + 2;
                    continue;
                }
            }
            // 逐字符推进（按 UTF-8 边界安全：直接取 char）
            let ch = text[i..].chars().next().unwrap();
            result.push(ch);
            i += ch.len_utf8();
        }
        (result, missing)
    }

    /// 替换请求配置里的所有字段（URL、params、headers、body、auth、settings 不受影响），
    /// 收集所有缺失变量并返回。敏感变量的真实值只用于替换，不进入返回值。
    pub fn apply_to_config(&self, config: &RequestConfig, url: &str) -> (RequestConfig, String, Vec<String>) {
        let mut missing: Vec<String> = Vec::new();
        let mut merge = |text: &str| {
            let (out, miss) = self.replace(text);
            for m in miss {
                if !missing.iter().any(|x| x == &m) {
                    missing.push(m);
                }
            }
            out
        };

        let resolved_url = merge(url);

        let mut resolved = config.clone();
        for p in &mut resolved.params {
            p.key = merge(&p.key);
            p.value = merge(&p.value);
        }
        for h in &mut resolved.headers {
            h.key = merge(&h.key);
            h.value = merge(&h.value);
        }
        for f in &mut resolved.body.form_data {
            f.key = merge(&f.key);
            f.value = merge(&f.value);
            f.file_name = merge(&f.file_name);
        }
        resolved.body.content = merge(&resolved.body.content);
        let a = &mut resolved.auth;
        a.username = merge(&a.username);
        a.password = merge(&a.password);
        a.token = merge(&a.token);
        a.key_name = merge(&a.key_name);
        a.key_value = merge(&a.key_value);

        (resolved, resolved_url, missing)
    }

    /// 返回变量键列表（用于 UI 提示可用变量，不含敏感值）。
    pub fn keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self.values.keys().cloned().collect();
        keys.sort();
        keys
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars() -> VariableSet {
        let mut set = VariableSet::default();
        set.values.insert("baseUrl".into(), ("http://localhost:8080".into(), false));
        set.values.insert("token".into(), ("secret-token".into(), true));
        set
    }

    #[test]
    fn replaces_known_variables() {
        let (out, missing) = vars().replace("{{baseUrl}}/api?token={{token}}");
        assert_eq!(out, "http://localhost:8080/api?token=secret-token");
        assert!(missing.is_empty());
    }

    #[test]
    fn missing_variables_not_silently_emptied() {
        let (out, missing) = vars().replace("{{baseUrl}}/{{unknown}}");
        assert_eq!(out, "http://localhost:8080/{{unknown}}");
        assert_eq!(missing, vec!["unknown"]);
    }

    #[test]
    fn precedence_local_overrides_global() {
        let all = vec![
            Variable::new(&VarScope::Global, "", "token".into(), "global".into(), false),
            Variable::new(&VarScope::Environment, "env1", "token".into(), "env".into(), true),
            Variable::new(&VarScope::Collection, "col1", "token".into(), "col".into(), false),
        ];
        let set = build_variable_set(&all, Some("col1"), Some("env1"), &[("token".into(), "local".into())]);
        let (out, _) = set.replace("{{token}}");
        assert_eq!(out, "local");
        // 去掉 local 后环境应胜出
        let set2 = build_variable_set(&all, Some("col1"), Some("env1"), &[]);
        let (out2, _) = set2.replace("{{token}}");
        assert_eq!(out2, "env");
    }

    #[test]
    fn disabled_variables_ignored() {
        let mut v = Variable::new(&VarScope::Global, "", "x".into(), "1".into(), false);
        v.enabled = false;
        let set = build_variable_set(&[v], None, None, &[]);
        let (_, missing) = set.replace("{{x}}");
        assert_eq!(missing, vec!["x"]);
    }
}
