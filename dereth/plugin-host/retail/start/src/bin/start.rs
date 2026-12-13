//! `dereth-retail-start`: starts the retail client with Dereth's plugin host loaded into it, for
//! the live harness. A 64-bit or a 32-bit Windows program.
//!
//! It starts the client suspended, loads the host library into it, calls the library's `start`
//! (which checks the client and writes its hooks, or writes nothing), then lets the client run
//! and exits. The exit code says what became of it: 0 the host is in, 1 the client runs without
//! it, 2 the client was not started. Once the client runs, the starter says its process's number
//! (`the client's process: <n>`), for a script that stops the client it started and no other.

use std::process::ExitCode;

use dereth_retail_start::settings::StartPlan;

fn main() -> ExitCode {
    let plan = match StartPlan::parse(std::env::args().skip(1)) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    run(&plan)
}

#[cfg(not(windows))]
fn run(_plan: &StartPlan) -> ExitCode {
    eprintln!("dereth-retail-start runs only on Windows, beside the retail client");
    ExitCode::from(2)
}

#[cfg(windows)]
fn run(plan: &StartPlan) -> ExitCode {
    let started = (|| {
        let host = match &plan.host {
            Some(h) => h.clone(),
            None => std::env::current_exe()
                .map_err(|e| e.to_string())?
                .with_file_name(dereth_retail_start::HOST_LIBRARY),
        };
        let client = std::fs::canonicalize(&plan.client)
            .map_err(|e| format!("{}: {e}", plan.client.display()))?;
        let mut command = std::process::Command::new(&client);
        command.args(&plan.client_args);
        if let Some(folder) = client.parent() {
            command.current_dir(folder);
        }
        dereth_retail_start::start(&mut command, &host, &plan.settings)
    })();
    match started {
        Ok(started) => {
            println!("the client's process: {}", started.child.id());
            if started.answer == 0 {
                println!("the client is running with Dereth's plugins");
                ExitCode::SUCCESS
            } else {
                println!("the client is running without Dereth's plugins (see the host's log)");
                ExitCode::from(1)
            }
        }
        Err(e) => {
            eprintln!("the client was not started: {e}");
            ExitCode::from(2)
        }
    }
}
