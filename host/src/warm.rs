//! Only the pristine Android VM forks. The owner never runs an app or starts helper threads.
use crate::{apk, card, disk, leave, link, os, restart, serve::Serve, Machine, Opt, SAY};
use std::{env, io::{ErrorKind, Read, Write}, net::SocketAddr, os::unix::net::UnixStream, time::{Duration, Instant}};

pub(super) struct Worker(UnixStream, Option<SocketAddr>);
const WROTE: &str = "TINYDROID_WROTE";
const LIMIT: usize = 1 << 20;

fn settings(data: &str) -> [String; 2] {
    ["/data/system/prefs", tinydroid_core::fw::os::KEPT].map(|p| disk::text(format!("{data}{p}")).unwrap_or_default())
}

pub(super) fn start(o: &Opt, guest: &mut String, view: &std::cell::RefCell<Serve>, clock: Instant, m: &mut Machine) -> Result<Option<Worker>, String> {
    if o.adb.is_some() || o.afds.is_some() || o.console || !o.apps.is_empty() || !o.apk.is_empty()
        || !env::args().any(|a| a == "--no-stats") || env::var_os("TINYDROID_KEY").is_none() { return Ok(None); }
    // Older images have only main. Preload framework resources, never an app's classes.
    let boot = m.vm.boot("Ltinydroid/Boot;");
    if m.vm.try_method(boot, "prepare", "()V").is_some() {
        m.vm.call_static("Ltinydroid/Boot;", "prepare", "()V", &[])?;
        m.vm.call_static("Landroid/content/res/Resources;", "getSystem", "()Landroid/content/res/Resources;", &[])?;
    }
    let mut page = view.borrow_mut();
    let base = settings(&o.data);
    let owner = std::process::id() as i32;
    let mut launches = 0;
    loop {
        if !os::one::look() { return Err("device lock lost".into()); }
        // A translator may have its own threads. Never fork a VM with shared event queues or other threads.
        if os::sock::belled() || !std::fs::read_dir("/proc/self/task").is_ok_and(|mut d| matches!(d.next(), Some(Ok(_))) && d.next().is_none()) {
            eprintln!("runtime: using exec"); return Ok(None);
        }
        let Ok((rx, tx)) = UnixStream::pair() else { return Ok(None) };
        if rx.set_read_timeout(Some(Duration::from_secs(5))).is_err() { return Ok(None); }
        // Accept the authenticated viewer before copying the descriptor table. A replacement
        // viewer accepted inside a worker will reconnect once at the next switch.
        let wait = Instant::now();
        while page.viewer().is_none() && wait.elapsed() < Duration::from_secs(2) {
            page.accept();
            if page.viewer().is_none() { page.sleep(100_000_000, vec![]); }
        }
        let pid = unsafe { libc::fork() };
        if pid < 0 { return Ok(None); }
        if pid == 0 {
            drop(rx);
            unsafe {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) != 0 || libc::getppid() != owner { libc::_exit(125); }
            }
            os::page::after_fork();
            os::one::OWNER.set(owner).unwrap();
            if !os::one::look() { unsafe { libc::_exit(125) } }
            return Ok(Some(Worker(tx, page.viewer())));
        }
        drop(tx);
        let result = receive(rx);
        let mut status = 0;
        loop {
            if unsafe { libc::waitpid(pid, &mut status, 0) } == pid { break; }
            let e = std::io::Error::last_os_error();
            if e.kind() != ErrorKind::Interrupted { return Err(e.to_string()); }
        }
        if status == 125 << 8 && result.as_ref().is_ok_and(String::is_empty) { eprintln!("runtime: worker protection unavailable, using exec"); return Ok(None); }
        if status != 0 { return Err(format!("runtime worker ended: {status}")); }
        let msg = result?;
        let [viewer, wrote, say, next] = decode(&msg).ok_or("invalid app switch")?;
        page.returned(viewer);
        disk::resume(wrote);
        env::set_var(WROTE, wrote);
        if say.is_empty() { env::remove_var(SAY); } else { env::set_var(SAY, say); }
        if settings(&o.data) != base { os::again(&restart(next, "", clock.elapsed().as_secs_f64(), page.keep())); }
        guest.clear(); guest.push_str(next);
        card::of(&o.data, apk(guest));
        link::begin(&o.data, true);
        launches += 1;
        eprintln!("runtime: base {owner}, switch {launches}");
    }
}

fn receive(mut rx: UnixStream) -> Result<String, String> {
    let mut bytes = Vec::new();
    let mut buf = [0; 4096];
    loop {
        match rx.read(&mut buf) {
            Ok(0) => return String::from_utf8(bytes).map_err(|e| e.to_string()),
            Ok(n) if bytes.len() + n <= LIMIT => bytes.extend_from_slice(&buf[..n]),
            Ok(_) => return Err("app switch too large".into()),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {
                if !os::one::look() { std::process::exit(crate::one::TAKEN); }
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}
fn decode(msg: &str) -> Option<[&str; 4]> {
    let mut fields = msg.split('\0');
    let parts = [fields.next()?, fields.next()?, fields.next()?, fields.next()?];
    fields.next().is_none().then_some(parts)
}
pub(super) fn finish(worker: &Worker, next: &str, page: &Serve, m: &mut Machine) -> ! {
    tinydroid_core::hands::halt();
    leave(m);
    let viewer = if !page.clean() || page.viewer() != worker.1 { "drop" } else if page.listening() { "sound" } else { "quiet" };
    let msg = format!("{viewer}\0{}\0{}\0{next}", disk::keep(), env::var(SAY).unwrap_or_default());
    let ok = msg.len() <= LIMIT && (&worker.0).write_all(msg.as_bytes()).is_ok();
    unsafe { libc::_exit(if ok { 0 } else { 1 }) }
}

#[test]
fn switches() {
    assert_eq!(decode("sound\x001 2\x00\x00"), Some(["sound", "1 2", "", ""]));
    assert_eq!(decode("quiet\x000 1\x00500 a\nb\x00/a b.apk intent:x y").unwrap()[3], "/a b.apk intent:x y");
    assert!(decode("drop\x000 0\x00").is_none());
    assert!(decode("drop\x000 0\x00\x00a\x00b").is_none());
}
