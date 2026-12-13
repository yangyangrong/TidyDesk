import {createRouter,createWebHashHistory} from 'vue-router';
export default createRouter({
  history:createWebHashHistory(),
  routes:[{
    path:'/',
    component:()=>import('../views/ShellView.vue'),
    children:[
      {path:'',name:'home',component:()=>import('../views/HomeView.vue')},
      {path:'tools',name:'tools',component:()=>import('../views/ToolCenterView.vue')},
      {path:'workflows',name:'workflows',component:()=>import('../views/PlatformView.vue')},
      {path:'my-tools',name:'my-tools',component:()=>import('../views/PlatformView.vue')},
      {path:'extensions',name:'extensions',component:()=>import('../views/PlatformView.vue')},
      {path:'tool/organize',name:'tool-organize',component:()=>import('../views/OrganizeView.vue')},
      {path:'tool/duplicates',name:'tool-duplicates',component:()=>import('../views/DuplicatesView.vue')},
      {path:'tool/pdf-merge',name:'tool-pdf-merge',component:()=>import('../views/PdfMergeView.vue')},
      {path:'tool/image-compress',name:'tool-image-compress',component:()=>import('../views/ImageCompressView.vue')},
      {path:'tool/image-convert',name:'tool-image-convert',component:()=>import('../views/ImageConvertView.vue')},
      {path:'tool/image-watermark',name:'tool-image-watermark',component:()=>import('../views/WatermarkView.vue')},
      {path:'tool/image-portrait-bg',name:'tool-image-portrait-bg',component:()=>import('../views/PortraitBgView.vue')},
      {path:'tool/:id',name:'tool',component:()=>import('../views/RenameView.vue')},
      {path:'tasks',name:'tasks',component:()=>import('../views/TasksView.vue')},
      {path:'about',name:'about',component:()=>import('../views/AboutView.vue')},
      {path:'coming/:id',name:'coming',component:()=>import('../views/ComingView.vue')}
    ]
  }]
});
