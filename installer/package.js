var w = new ActiveXObject("WindowsInstaller.Installer"), fs=new ActiveXObject("Scripting.FileSystemObject");
var source=fs.GetParentFolderName(fs.GetParentFolderName(WScript.ScriptFullName));
var db=w.OpenDatabase(fs.GetAbsolutePathName("Nova.msi"),3);
function sql(s){var v=db.OpenView(s);v.Execute();v.Close();}
var fields={_Streams:"`Name`,`Data`"};function table(n,cols,key){ WScript.Echo(n);fields[n]=cols.replace(/ [^,]*/g,"").replace(/[^,]+/g,"`$&`");
 var names=[], parts=cols.split(",");
 for(var i=0;i<parts.length;i++){var t=parts[i].indexOf(" "); names.push("`"+parts[i].substr(0,t)+"`"+parts[i].substr(t));}
 sql("CREATE TABLE `"+n+"` ("+names.join(",")+" PRIMARY KEY `"+key+"`)");
}
function insert(n,vals){
 var r=w.CreateRecord(vals.length), q=[];
 for(var i=0;i<vals.length;i++){
  var x=vals[i];q.push("?");
  if(x==null)continue;
  if(typeof x=="number") r.IntegerData(i+1)=x;
  else if(typeof x=="object")r.SetStream(i+1,fs.GetAbsolutePathName(x.path));
  else r.StringData(i+1)=x;
 }
 var v=db.OpenView("INSERT INTO `"+n+"` ("+fields[n]+") VALUES ("+q.join(",")+")");v.Execute(r);v.Close();
}
try{
var summary=db.SummaryInformation(20);
summary.Property(2)="Installation Database";summary.Property(3)="Nova";summary.Property(4)="Nova Studio";summary.Property(7)="x64;1033";
summary.Property(9)=WScript.Arguments.Item(0);summary.Property(14)=500;summary.Property(15)=10;summary.Persist();
table("Property","Property CHAR(72) NOT NULL,Value CHAR(0) NOT NULL LOCALIZABLE","Property");
var props={ProductCode:"{2E22C0C6-ADFF-4D36-A86E-BC0D6A43EC38}",UpgradeCode:"{77BA46EE-F32E-46AB-9131-FBD1F4501227}",ProductName:"Nova",ProductVersion:"0.4.2",ProductLanguage:"1033",Manufacturer:"Nova Studio",ARPPRODUCTICON:"Nova.ico",ARPINSTALLLOCATION:"[APPDIR]",ARPNOMODIFY:"1",ARPNOREPAIR:"1",SecureCustomProperties:"OLDER_NOVA;NEWER_NOVA",DefaultUIFont:"DlgFont8"};
for(var k in props)insert("Property",[k,props[k]]);
table("Directory","Directory CHAR(72) NOT NULL,Directory_Parent CHAR(72),DefaultDir CHAR(255) NOT NULL LOCALIZABLE","Directory");
insert("Directory",["TARGETDIR",null,"SourceDir"]);insert("Directory",["LocalAppDataFolder","TARGETDIR","."]);insert("Directory",["USERAPPS","LocalAppDataFolder","Programs"]);insert("Directory",["APPDIR","USERAPPS","Nova"]);insert("Directory",["DesktopFolder","TARGETDIR","."]);insert("Directory",["ProgramMenuFolder","TARGETDIR","."]);
table("Component","Component CHAR(72) NOT NULL,ComponentId CHAR(38),Directory_ CHAR(72) NOT NULL,Attributes SHORT NOT NULL,Condition CHAR(255),KeyPath CHAR(72)","Component");
table("Feature","Feature CHAR(38) NOT NULL,Feature_Parent CHAR(38),Title CHAR(64) LOCALIZABLE,Description CHAR(255) LOCALIZABLE,Display SHORT,Level SHORT NOT NULL,Directory_ CHAR(72),Attributes SHORT NOT NULL","Feature");
table("FeatureComponents","Feature_ CHAR(38) NOT NULL,Component_ CHAR(72) NOT NULL","Feature_`,`Component_");
table("File","File CHAR(72) NOT NULL,Component_ CHAR(72) NOT NULL,FileName CHAR(255) NOT NULL LOCALIZABLE,FileSize LONG NOT NULL,Version CHAR(72),Language CHAR(20),Attributes SHORT,Sequence SHORT NOT NULL","File");
insert("Feature",["Engine",null,"Nova","Nova 3D editor",1,1,"APPDIR",0]);
insert("Component",["Studio","{ECEC2CE2-9B14-43F8-9017-4D04F9430F34}","APPDIR",256,null,"Studio"]);
insert("Component",["Guide","{56869982-2C84-436D-8C5A-A8DB0377D137}","APPDIR",256,null,"Guide"]);
insert("FeatureComponents",["Engine","Studio"]);insert("FeatureComponents",["Engine","Guide"]);
insert("File",["Studio","Studio","Nova.exe",fs.GetFile("Nova.exe").Size,"0.4.2.0","1033",512,1]);
insert("File",["Guide","Guide","README.md",fs.GetFile("README.md").Size,null,null,512,2]);
table("Media","DiskId SHORT NOT NULL,LastSequence SHORT NOT NULL,DiskPrompt CHAR(64) LOCALIZABLE,Cabinet CHAR(255),VolumeLabel CHAR(32),Source CHAR(72)","DiskId");
insert("Media",[1,2,null,"#studio.cab",null,null]);
insert("_Streams",["studio.cab",{path:"studio.cab"}]);
table("Icon","Name CHAR(72) NOT NULL,Data OBJECT NOT NULL","Name");insert("Icon",["Nova.ico",{path:source+"\\Nova.ico"}]);
table("Shortcut","Shortcut CHAR(72) NOT NULL,Directory_ CHAR(72) NOT NULL,Name CHAR(128) NOT NULL LOCALIZABLE,Component_ CHAR(72) NOT NULL,Target CHAR(72) NOT NULL,Arguments CHAR(255),Description CHAR(255) LOCALIZABLE,Hotkey SHORT,Icon_ CHAR(72),IconIndex SHORT,ShowCmd SHORT,WkDir CHAR(72)","Shortcut");
for(var i=0;i<2;i++)insert("Shortcut",["Nova"+i,i?"DesktopFolder":"ProgramMenuFolder","Nova","Studio","[#Studio]",null,"Open the Nova 3D game engine",null,"Nova.ico",0,1,"APPDIR"]);
table("InstallExecuteSequence","Action CHAR(72) NOT NULL,Condition CHAR(255),Sequence SHORT","Action");
table("Upgrade","UpgradeCode CHAR(38) NOT NULL,VersionMin CHAR(20),VersionMax CHAR(20),Language CHAR(255),Attributes LONG NOT NULL,Remove CHAR(255),ActionProperty CHAR(72) NOT NULL","UpgradeCode`,`VersionMin`,`VersionMax`,`Language`,`Attributes");
insert("Upgrade",[props.UpgradeCode,"0.0.0",props.ProductVersion,null,256,null,"OLDER_NOVA"]);
insert("Upgrade",[props.UpgradeCode,props.ProductVersion,null,null,2,null,"NEWER_NOVA"]);
table("LaunchCondition","Condition CHAR(255) NOT NULL,Description CHAR(255) NOT NULL LOCALIZABLE","Condition");
insert("LaunchCondition",["Installed OR NOT NEWER_NOVA","A newer version of Nova is already installed."]);
var actions={FindRelatedProducts:25,LaunchConditions:100,CostInitialize:800,FileCost:900,CostFinalize:1000,InstallValidate:1400,InstallInitialize:1500,RemoveExistingProducts:1520,ProcessComponents:1600,UnpublishFeatures:1800,RemoveShortcuts:3200,RemoveFiles:3500,InstallFiles:4000,CreateShortcuts:4500,RegisterUser:6000,RegisterProduct:6100,PublishFeatures:6300,PublishProduct:6400,InstallFinalize:6600};
for(var a in actions)insert("InstallExecuteSequence",[a,null,actions[a]]);
db.Commit();WScript.Echo("Created Nova.msi");
}catch(e){WScript.Echo(e.description);WScript.Quit(1);}






