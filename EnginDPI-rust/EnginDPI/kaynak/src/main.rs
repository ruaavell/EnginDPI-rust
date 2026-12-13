// EnginDPI: zapret2 (bol-van) winws2 motoru icin Windows yoneticisi
use std::{env, fs, io::{self, Write}, path::PathBuf, process::{Child, Command, Stdio}, thread::sleep, time::Duration};

const SITES: &str = "discord.com\r\ndiscord.gg\r\ndiscordapp.com\r\ndiscordapp.net\r\ndiscord.media\r\n";

const STRATEGIES: [&str; 5] = [
    "--lua-desync=multidisorder:pos=midsld",
    "--lua-desync=multidisorder:pos=1,midsld",
    "--lua-desync=multisplit:pos=2:seqovl=1",
    "--lua-desync=fake:blob=fake_default_tls:tcp_md5:repeats=6 --lua-desync=multidisorder:pos=midsld",
    "--lua-desync=fake:blob=fake_default_tls:tcp_md5:repeats=11:tls_mod=rnd,dupsid,sni=www.google.com --lua-desync=multidisorder:pos=1,midsld",
];

const DOWNLOAD: &str = r#"
$sha='caf11b2d799325453e7eb9faa7217f771a268bfb'; $t="$env:TEMP\engindpi_dl"
[Net.ServicePointManager]::SecurityProtocol='Tls12'
Remove-Item $t -Recurse -Force -ErrorAction SilentlyContinue
New-Item $t,'{DIR}\engine' -ItemType Directory -Force | Out-Null
Invoke-WebRequest "https://github.com/bol-van/zapret-win-bundle/archive/$sha.zip" -OutFile "$t\b.zip" -UseBasicParsing
Expand-Archive "$t\b.zip" $t -Force
Copy-Item "$t\zapret-win-bundle-$sha\zapret-winws\*" '{DIR}\engine' -Recurse -Force
Remove-Item $t -Recurse -Force
"#;

const DNS_SET: &str = r#"
$b='{DIR}\dns-yedek.txt'
$ips='1.1.1.1','1.0.0.1','2606:4700:4700::1111','2606:4700:4700::1001'
$reg='HKLM:\SYSTEM\CurrentControlSet\Services'
foreach($a in Get-NetAdapter -Physical | Where-Object Status -eq 'Up'){
  $g=$a.InterfaceGuid
  if(-not ((Test-Path $b) -and (Select-String -Path $b -SimpleMatch $g -Quiet))){
    $o4=(Get-ItemProperty "$reg\Tcpip\Parameters\Interfaces\$g" -ErrorAction SilentlyContinue).NameServer
    $o6=(Get-ItemProperty "$reg\Tcpip6\Parameters\Interfaces\$g" -ErrorAction SilentlyContinue).NameServer
    Add-Content $b "$g|$o4|$o6"
  }
  foreach($ip in $ips){
    $k= if($ip.Contains(':')){'Doh6'}else{'Doh'}
    $p="$reg\Dnscache\InterfaceSpecificParameters\$g\DohInterfaceSettings\$k\$ip"
    if(-not (Test-Path $p)){ New-Item $p -Force | Out-Null; New-ItemProperty $p DohFlags -Value 1 -PropertyType QWord -Force | Out-Null }
  }
  $cur=(Get-DnsClientServerAddress -InterfaceIndex $a.ifIndex -AddressFamily IPv4).ServerAddresses
  if($cur -notcontains '1.1.1.1'){ Set-DnsClientServerAddress -InterfaceIndex $a.ifIndex -ServerAddresses $ips; Clear-DnsClientCache }
}
"#;

const DNS_RESTORE: &str = r#"
$b='{DIR}\dns-yedek.txt'
if(Test-Path $b){
  foreach($l in Get-Content $b){
    $g,$o4,$o6=$l.Split('|')
    Remove-Item "HKLM:\SYSTEM\CurrentControlSet\Services\Dnscache\InterfaceSpecificParameters\$g\DohInterfaceSettings" -Recurse -Force -ErrorAction SilentlyContinue
    $a=Get-NetAdapter | Where-Object InterfaceGuid -eq $g
    if($a){
      Set-DnsClientServerAddress -InterfaceIndex $a.ifIndex -ResetServerAddresses
      $s=@("$o4,$o6" -split '[, ]' | Where-Object {$_})
      if($s){ Set-DnsClientServerAddress -InterfaceIndex $a.ifIndex -ServerAddresses $s }
    }
  }
  Remove-Item $b
  Clear-DnsClientCache
}
"#;

const TASK: &str = r#"
$act=New-ScheduledTaskAction -Execute '{DIR}\EnginDPI.exe' -Argument 'run'
$trg=New-ScheduledTaskTrigger -AtStartup
$usr=New-ScheduledTaskPrincipal -UserId 'SYSTEM' -RunLevel Highest
$set=New-ScheduledTaskSettingsSet -ExecutionTimeLimit 0 -RestartCount 999 -RestartInterval (New-TimeSpan -Minutes 1) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
Register-ScheduledTask EnginDPI -Action $act -Trigger $trg -Principal $usr -Settings $set -Force | Out-Null
Start-ScheduledTask EnginDPI
"#;

fn dir() -> PathBuf {
    PathBuf::from(env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into())).join("EnginDPI")
}

fn quiet(cmd: &str, args: &[&str]) -> bool {
    Command::new(cmd).args(args).stdout(Stdio::null()).stderr(Stdio::null())
        .status().map(|s| s.success()).unwrap_or(false)
}

fn ps(name: &str, body: &str) -> bool {
    let file = dir().join(format!("{name}.ps1"));
    let script = format!("$ErrorActionPreference='Stop'\n{}", body.replace("{DIR}", &dir().to_string_lossy()));
    if fs::write(&file, script).is_err() { return false; }
    Command::new("powershell").args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(&file)
        .status().map(|s| s.success()).unwrap_or(false)
}

fn log(msg: &str) {
    let p = dir().join("engin.log");
    if fs::metadata(&p).map(|m| m.len() > 1_000_000).unwrap_or(false) { let _ = fs::remove_file(&p); }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(p) {
        let t = std::time::UNIX_EPOCH.elapsed().map(|d| d.as_secs()).unwrap_or(0);
        let _ = writeln!(f, "{t} {msg}");
    }
}

fn start_engine(i: usize) -> io::Result<Child> {
    quiet("taskkill", &["/f", "/im", "winws2.exe"]);
    let engine = dir().join("engine");
    let hosts = "--hostlist=../sites.txt";
    let mut a: Vec<&str> = vec![
        "--wf-tcp-out=443",
        "--lua-init=@lua/zapret-lib.lua",
        "--lua-init=@lua/zapret-antidpi.lua",
        "--wf-raw-part=@windivert.filter/windivert_part.discord_media.txt",
        "--wf-raw-part=@windivert.filter/windivert_part.stun.txt",
        "--wf-raw-part=@windivert.filter/windivert_part.quic_initial_ietf.txt",
        "--filter-tcp=443", "--filter-l7=tls", hosts, "--out-range=-d10", "--payload=tls_client_hello",
    ];
    a.extend(STRATEGIES[i].split(' '));
    a.extend([
        "--new", "--filter-udp=443", "--filter-l7=quic", hosts, "--payload=quic_initial",
        "--lua-desync=fake:blob=fake_default_quic:repeats=11",
        "--new", "--filter-l7=stun,discord", "--payload=stun,discord_ip_discovery",
        "--lua-desync=fake:blob=0x00000000000000000000000000000000:repeats=2",
    ]);
    log(&format!("strateji {i} basliyor"));
    Command::new(engine.join("winws2.exe")).current_dir(&engine).args(a)
        .stdout(Stdio::null()).stderr(Stdio::null()).spawn()
}

fn reachable(url: &str) -> bool { quiet("curl.exe", &["-s", "-o", "NUL", "--max-time", "8", url]) }

fn run() {
    let state = dir().join("state.txt");
    let mut i = fs::read_to_string(&state).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0usize) % STRATEGIES.len();
    let (mut tried, mut ticks) = (0, 0u32);
    loop {
        ps("dns-ayarla", DNS_SET);
        let mut child = match start_engine(i) {
            Ok(c) => c,
            Err(e) => { log(&format!("motor acilamadi: {e}")); sleep(Duration::from_secs(60)); continue; }
        };
        sleep(Duration::from_secs(5));
        let mut fail = 0;
        while matches!(child.try_wait(), Ok(None)) && fail < 3 {
            if reachable("https://discord.com") {
                fail = 0; tried = 0;
                let _ = fs::write(&state, i.to_string());
                sleep(Duration::from_secs(120));
                ticks += 1;
                if ticks % 5 == 0 { ps("dns-ayarla", DNS_SET); }
            } else if reachable("https://www.google.com") {
                fail += 1; sleep(Duration::from_secs(5));
            } else {
                sleep(Duration::from_secs(15)); // internet yok
            }
        }
        let _ = child.kill();
        let _ = child.wait();
        i = (i + 1) % STRATEGIES.len();
        tried += 1;
        if tried >= STRATEGIES.len() { log("hicbiri calismadi, 10 dk bekleniyor"); sleep(Duration::from_secs(600)); tried = 0; }
    }
}

fn stop_service() {
    quiet("schtasks", &["/end", "/tn", "EnginDPI"]);
    quiet("taskkill", &["/f", "/im", "winws2.exe"]);
    sleep(Duration::from_secs(2));
}

fn install() -> Result<(), String> {
    let d = dir();
    stop_service();
    fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    println!("Motor indiriliyor...");
    if !ps("indir", DOWNLOAD) { return Err("motor indirilemedi (antivirus veya internet?)".into()); }
    let me = env::current_exe().map_err(|e| e.to_string())?;
    let target = d.join("EnginDPI.exe");
    if me != target { fs::copy(&me, &target).map_err(|e| e.to_string())?; }
    if !d.join("sites.txt").exists() { fs::write(d.join("sites.txt"), SITES).map_err(|e| e.to_string())?; }
    println!("DNS ayarlaniyor...");
    let dns_ok = ps("dns-ayarla", DNS_SET)
        && ps("dns-test", "Resolve-DnsName google.com -Type A -DnsOnly | Out-Null");
    if !dns_ok {
        ps("dns-geri", DNS_RESTORE);
        return Err("DNS calismadi, eski ayarlar geri yuklendi".into());
    }
    if !ps("gorev", TASK) { ps("dns-geri", DNS_RESTORE); return Err("otomatik baslatma kurulamadi".into()); }
    Ok(())
}

fn uninstall() -> Result<(), String> {
    stop_service();
    quiet("schtasks", &["/delete", "/tn", "EnginDPI", "/f"]);
    quiet("sc", &["stop", "WinDivert"]);
    fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    if !ps("dns-geri", DNS_RESTORE) { return Err("DNS geri yuklenemedi, klasor silinmedi".into()); }
    // exe klasorun icinden calisiyor olabilir: silme islemini biraz sonraya birak
    let cmd = format!("Start-Process powershell -WindowStyle Hidden -ArgumentList '-NoProfile -Command Start-Sleep 20; Remove-Item -LiteralPath ''{}'' -Recurse -Force'", dir().display());
    quiet("powershell", &["-NoProfile", "-Command", &cmd]);
    Ok(())
}

fn status() {
    let task = quiet("schtasks", &["/query", "/tn", "EnginDPI"]);
    println!("Otomatik baslatma: {}", if task { "kurulu" } else { "yok" });
    println!("Discord erisimi: {}", if reachable("https://discord.com") { "acik" } else { "kapali" });
    if let Ok(s) = fs::read_to_string(dir().join("engin.log")) {
        for l in s.lines().rev().take(8) { println!("  {l}"); }
    }
}

fn line() -> String {
    let mut s = String::new();
    if io::stdin().read_line(&mut s).unwrap_or(0) == 0 { std::process::exit(0); }
    s.trim().to_string()
}

fn main() {
    if env::args().nth(1).as_deref() == Some("run") { return run(); }
    if !quiet("net", &["session"]) {
        let me = env::current_exe().unwrap_or_default().to_string_lossy().replace('\'', "''");
        quiet("powershell", &["-NoProfile", "-Command", &format!("Start-Process -FilePath '{me}' -Verb RunAs")]);
        return;
    }
    loop {
        println!("\nEnginDPI\n 1) Kur / guncelle\n 2) Kaldir (DNS eski haline doner)\n 3) Durum\n 0) Cikis");
        let result = match line().as_str() {
            "1" => install().map(|_| println!("Kuruldu. Bu pencereyi kapatabilirsin.")),
            "2" => uninstall().map(|_| println!("Kaldirildi.")),
            "3" => { status(); Ok(()) }
            "0" => return,
            _ => Ok(()),
        };
        if let Err(e) = result { println!("HATA: {e}"); }
    }
}
