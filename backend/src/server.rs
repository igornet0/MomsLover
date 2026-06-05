use crate::config::RunConfig;
use crate::logger::Logger;
use crate::proxy::{build_http_client, handle_request, ProxyState};
use hyper::service::service_fn;
use hyper_util::rt::{TokioExecutor, TokioIo};
use hyper_util::server::conn::auto::Builder as AutoBuilder;
use std::io::Write as _;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

pub async fn run(config: RunConfig) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let listen_addr = config
        .listen_addr()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    let upstream_uri = config
        .upstream_uri()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;

    let logger = Arc::new(Logger::new(&config.log_file)?);
    let client = build_http_client();

    let state = Arc::new(ProxyState {
        client,
        upstream_base: upstream_uri,
        logger: logger.clone(),
        trust_forwarded: config.trust_forwarded,
    });

    let listener = TcpListener::bind(listen_addr).await?;
    let log_path = &config.log_file;
    let banner = format!(
        "proxy-agent listening on {listen_addr} -> {}, log: {log_path}",
        config.upstream
    );
    println!("{banner}");
    eprintln!("{banner}");
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();

    let shutdown = CancellationToken::new();
    let in_flight = Arc::new(AtomicUsize::new(0));

    let shutdown_token = shutdown.clone();
    tokio::spawn(async move {
        shutdown_signal().await;
        shutdown_token.cancel();
    });

    loop {
        tokio::select! {
            biased;

            _ = shutdown.cancelled() => break,

            accept_result = listener.accept() => {
                let (stream, peer_addr) = accept_result?;
                let io = TokioIo::new(stream);
                let state = state.clone();
                let in_flight = in_flight.clone();
                let shutdown = shutdown.clone();

                in_flight.fetch_add(1, Ordering::SeqCst);

                tokio::spawn(async move {
                    struct InFlightGuard(Arc<AtomicUsize>);
                    impl Drop for InFlightGuard {
                        fn drop(&mut self) {
                            self.0.fetch_sub(1, Ordering::SeqCst);
                        }
                    }
                    let _guard = InFlightGuard(in_flight);

                    let service = service_fn(move |req| {
                        let state = state.clone();
                        async move {
                            Ok::<_, hyper::Error>(handle_request(state, req, peer_addr).await)
                        }
                    });

                    let builder = AutoBuilder::new(TokioExecutor::new());
                    let conn = builder.serve_connection_with_upgrades(io, service);

                    tokio::select! {
                        result = conn => {
                            if let Err(err) = result {
                                eprintln!("connection error: {err}");
                            }
                        }
                        _ = shutdown.cancelled() => {}
                    }
                });
            }
        }
    }

    while in_flight.load(Ordering::SeqCst) > 0 {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }

    eprintln!("proxy-agent shut down");
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = tokio::signal::ctrl_c();

    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};

        let mut terminate =
            signal(SignalKind::terminate()).expect("failed to install SIGTERM handler");

        tokio::select! {
            _ = ctrl_c => {}
            _ = terminate.recv() => {}
        }
    }

    #[cfg(not(unix))]
    {
        let _ = ctrl_c.await;
    }
}
