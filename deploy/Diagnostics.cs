using System;
using System.Text;
using System.Diagnostics;
using System.IO;
using System.Windows.Forms;
using System.Collections.Generic;
using Microsoft.Win32;
using System.Reflection;
[assembly:AssemblyVersion("0.4.1.0")]
class Diagnostic {
 static StringBuilder report = new StringBuilder();
 static void Line(string a,object v) {report.AppendLine(a+"  "+v);}
 static string VersionOf(string path) {
  if(!File.Exists(path))return "未找到";
  try {return FileVersionInfo.GetVersionInfo(path).ProductVersion??"版本未知";}catch{return "不可读";}
 }
 static void Examine(string path) {
  if(!File.Exists(path))return;
  try{
   using(var f=new FileStream(path,FileMode.Open,FileAccess.Read,FileShare.ReadWrite)){
    f.Seek(Math.Max(0,f.Length-256*1024),SeekOrigin.Begin);
    var input=new StreamReader(f).ReadToEnd();
    foreach(var s in new[]{"Could not reserve enough space","OutOfMemoryError","insufficient memory","EXCEPTION_ACCESS_VIOLATION","GLFW error","failed to create window","OpenGL is not supported","AccessDeniedException","UnsupportedClassVersionError","ModLoadingException","ClassNotFoundException","录入失败","启动失败","游戏异常退出","内存分配失败","图形初始化失败","无法启动 Java","下载或校验失败","Java 21 运行检查失败","更新签名无效","HTTP 403","HTTP 429","连接超时","Connection timed out","SSLHandshakeException","UnknownHostException"}){
     if(input.IndexOf(s,StringComparison.OrdinalIgnoreCase)>=0)Line("  发现关键词",s);
    }
   }
  }catch{Line("读取","文件不可用");}
 }
 static void Check(string dir){
  Line("OuseCraft 诊断",DateTime.Now.ToString("s"));
  Line("Windows 内部版本",Registry.GetValue(@"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows NT\CurrentVersion","CurrentBuildNumber","未知"));
  Line("64 位系统",Environment.Is64BitOperatingSystem);
  var id=@"\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
  Line("WebView2",Registry.GetValue(@"HKEY_LOCAL_MACHINE\SOFTWARE\WOW6432Node"+id,"pv",null)??Registry.GetValue(@"HKEY_CURRENT_USER\SOFTWARE"+id,"pv",null)??"未检测到");
  Line("Windows tar",File.Exists(Path.Combine(Environment.SystemDirectory,"tar.exe")));
  Line("启动器版本",VersionOf(Path.Combine(dir,"OuseCraft.exe")));
  string game=Path.Combine(dir,".minecraft");
  if(Path.GetFileName(dir)==".minecraft")game=dir;
  var local=Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
  if(!Directory.Exists(game)&&Directory.Exists(Path.Combine(local,"OuseCraft","1.21.1")))game=Path.Combine(local,"OuseCraft","1.21.1");
  Line("游戏目录存在",Directory.Exists(game));Line("路径长度",game.Length);
  Line("随附 Java",VersionOf(Path.Combine(game,@"runtime\bin\java.exe")));
  foreach(var rel in new[]{"agent.jar","launch.json","mods","libraries","assets"})Line(rel,File.Exists(Path.Combine(game,rel))||Directory.Exists(Path.Combine(game,rel)));
  foreach(var path in new[]{Path.Combine(local,@"OuseCraft\logs\launcher.log"),Path.Combine(local,@"OuseCraft\logs\game-launch.log"),Path.Combine(game,@"logs\latest.log"),Path.Combine(game,@"logs\debug.log")}){
   Line(Path.GetFileName(path),File.Exists(path)?File.GetLastWriteTime(path).ToString("s"):"未生成");Examine(path);
  }
  if(Directory.Exists(game)){
   var list=Directory.GetFiles(game,"hs_err_pid*.log");Line("JVM 崩溃报告数",list.Length);
   if(list.Length>0){Array.Sort(list,(a,b)=>File.GetLastWriteTime(b).CompareTo(File.GetLastWriteTime(a)));Examine(list[0]);}
  }
  try{
   using(var ev=new EventLog("Application")){
    for(int i=ev.Entries.Count-1, n=0;i>=0&&n++<400;i--){
     var e=ev.Entries[i];if(e.TimeGenerated<DateTime.Now.AddDays(-3))break;
     if(e.InstanceId!=1000&&e.InstanceId!=1001)continue;
     var r=e.ReplacementStrings;
     foreach(var item in new[]{"javaw.exe","java.exe","OuseCraft.exe"})if(Array.Exists(r,x=>item.Equals(x,StringComparison.OrdinalIgnoreCase)))Line("Windows 崩溃事件 "+e.TimeGenerated.ToString("s"),item+" ID "+e.InstanceId);
    }
   }
  }catch{Line("Windows 事件记录","不可用");}
 }
 [STAThread] static void Main(string[] args){
  try{
   Application.EnableVisualStyles();
   bool test=args.Length==1&&args[0]=="--self-test";
   string dir=AppDomain.CurrentDomain.BaseDirectory.TrimEnd('\\');
   if(!test&&!Directory.Exists(Path.Combine(dir,".minecraft"))){
    using(var f=new FolderBrowserDialog()){
     f.Description="选择包含 OuseCraft.exe 和 .minecraft 的安装文件夹";f.ShowNewFolderButton=false;
     if(f.ShowDialog()!=DialogResult.OK)return;
     dir=f.SelectedPath;
    }
   }
   Check(dir);
   if(test){File.WriteAllText(Path.Combine(dir,"diagnostic-test.txt"),report.ToString(),Encoding.UTF8);return;}
   using(var save=new SaveFileDialog()){
    save.Filter="文本报告 (*.txt)|*.txt";save.FileName="OuseCraft-check.txt";
    if(save.ShowDialog()!=DialogResult.OK)return;
    File.WriteAllText(save.FileName,report.ToString(),Encoding.UTF8);
    Process.Start(Path.Combine(Environment.SystemDirectory,"notepad.exe"),"\""+save.FileName+"\"");
   }
  }catch(Exception e){MessageBox.Show("无法完成诊断："+e.GetType().Name,"OuseCraft");Environment.ExitCode=1;}
 }
}
