;; TidyDesk 安装程序自定义钩子
;; 作用：把许可协议页改为「我接受 / 我不接受」两个单选按钮，
;;       默认两个都不选，用户必须手动点选「我接受」才能继续安装。

;; 启用单选按钮模式的许可页（NSIS 原生行为：初始两项均未选中，继续按钮禁用）
!define MUI_LICENSEPAGE_RADIOBUTTONS
!define MUI_LICENSEPAGE_RADIOBUTTONS_TEXT_ACCEPT "我接受许可证协议中的条款(&A)"
!define MUI_LICENSEPAGE_RADIOBUTTONS_TEXT_DECLINE "我不接受许可证协议中的条款(&N)"
