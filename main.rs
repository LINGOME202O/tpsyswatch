use std::fmt;
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use sysinfo::System;
use chrono::Local;

// --- ÉTAPE 1 : Modélisation [cite: 13, 14, 17] ---
#[derive(Debug, Clone)]
struct CpuInfo { usage: f32 }

#[derive(Debug, Clone)]
struct MemInfo { total: u64, used: u64 }

#[derive(Debug, Clone)]
struct ProcessInfo { pid: u32, name: String, cpu_usage: f32 }

#[derive(Debug, Clone)]
struct SystemSnapshot {
    cpu: CpuInfo,
    mem: MemInfo,
    processes: Vec<ProcessInfo>,
}

impl fmt::Display for SystemSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        writeln!(f, "\n=== SYSWATCH REPORT ({}) ===", Local::now().format("%H:%M:%S"))?;
        writeln!(f, "CPU Usage:  {:.2}%", self.cpu.usage)?;
        writeln!(f, "Memory:     {} / {} MB", self.mem.used / 1024 / 1024, self.mem.total / 1024 / 1024)?;
        writeln!(f, "Top 5 Processes:")?;
        for p in &self.processes {
            writeln!(f, "  [{}] {:<15} | {:.2}%", p.pid, p.name, p.cpu_usage)?;
        }
        Ok(())
    }
}

// --- ÉTAPE 2 : Collecte réelle [cite: 20, 21, 23] ---
fn collect_snapshot(sys: &mut System) -> SystemSnapshot {
    sys.refresh_all();
    
    let cpu = CpuInfo { usage: sys.global_cpu_info().cpu_usage() };
    let mem = MemInfo { total: sys.total_memory(), used: sys.used_memory() };
    
    let mut processes: Vec<ProcessInfo> = sys.processes().values()
        .map(|p| ProcessInfo {
            pid: p.pid().as_u32(),
            name: p.name().to_string(),
            cpu_usage: p.cpu_usage(),
        })
        .collect();
    
    processes.sort_by(|a, b| b.cpu_usage.partial_cmp(&a.cpu_usage).unwrap_or(std::cmp::Ordering::Equal));
    processes.truncate(5);

    SystemSnapshot { cpu, mem, processes }
}

// --- ÉTAPE 3 : Formatage [cite: 24, 25, 27] ---
fn format_response(snapshot: &SystemSnapshot, command: &str) -> String {
    match command.trim().to_lowercase().as_str() {
        "cpu"  => format!("CPU Usage: {:.2}%\n", snapshot.cpu.usage),
        "mem"  => format!("Memory: {}/{} MB\n", snapshot.mem.used/1024/1024, snapshot.mem.total/1024/1024),
        "ps"   => {
            let mut res = String::from("Top Processes:\n");
            for p in &snapshot.processes {
                res.push_str(&format!("[{}] {}: {:.2}%\n", p.pid, p.name, p.cpu_usage));
            }
            res
        },
        "all"  => format!("{}", snapshot),
        "help" => "Commands: cpu, mem, ps, all, help, quit\n".to_string(),
        "quit" => "Goodbye!\n".to_string(),
        _      => "Unknown command. Type 'help'.\n".to_string(),
    }
}

// --- ÉTAPE 5 : Log (Bonus) [cite: 33, 34, 36] ---
fn log_event(msg: &str) {
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open("syswatch.log") {
        let _ = writeln!(file, "[{}] {}", Local::now().format("%Y-%m-%d %H:%M:%S"), msg);
    }
}

// --- ÉTAPE 4 : Serveur TCP [cite: 28, 29, 31, 32] ---
fn main() {
    // Initialisation vide
    let snapshot = Arc::new(Mutex::new(SystemSnapshot {
        cpu: CpuInfo { usage: 0.0 },
        mem: MemInfo { total: 0, used: 0 },
        processes: vec![],
    }));

    // Thread de mise à jour (toutes les 5 secondes) [cite: 32]
    let snapshot_for_update = Arc::clone(&snapshot);
    thread::spawn(move || {
        let mut sys = System::new_all();
        loop {
            let new_data = collect_snapshot(&mut sys);
            if let Ok(mut data) = snapshot_for_update.lock() {
                *data = new_data;
            }
            thread::sleep(Duration::from_secs(5));
        }
    });

    let listener = TcpListener::bind("127.0.0.1:7878").expect("Could not bind to port 7878");
    println!("Serveur SysWatch actif sur 127.0.0.1:7878");

    for stream in listener.incoming() {
        match stream {
            Ok(s) => {
                let snap_clone = Arc::clone(&snapshot);
                thread::spawn(move || handle_client(s, snap_clone));
            }
            Err(e) => eprintln!("Connection failed: {}", e),
        }
    }
}

fn handle_client(mut stream: TcpStream, snapshot: Arc<Mutex<SystemSnapshot>>) {
    let mut buffer = [0; 512];
    log_event("New client connected");

    loop {
        match stream.read(&mut buffer) {
            Ok(0) => break, // Déconnexion
            Ok(n) => {
                let input = String::from_utf8_lossy(&buffer[..n]);
                let cmd = input.trim();
                
                if cmd == "quit" { break; }

                let response = {
                    let data = snapshot.lock().unwrap();
                    format_response(&data, cmd)
                };

                if let Err(_) = stream.write_all(response.as_bytes()) { break; }
            }
            Err(_) => break,
        }
    }
    log_event("Client disconnected");
}