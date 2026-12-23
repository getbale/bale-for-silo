//! TCP connection racing for the shared HTTP client.

use std::io;
use std::net::{SocketAddr, TcpStream};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use ureq::unversioned::transport::{
    ConnectProxyConnector, ConnectionDetails, Connector, Either, LazyBuffers, RustlsConnector,
    ShutdownHandle, Transport,
};
use ureq::{Error, Timeout};

use crate::http::{CachingResolver, resolver_key};
use crate::http_tcp::TcpTransport;

const ATTEMPT_DELAY: Duration = Duration::from_millis(250);

pub(crate) fn connector(resolver: CachingResolver) -> impl Connector {
    ().chain(ConnectProxyConnector::default())
        .chain(RacingConnector(resolver))
        .chain(RustlsConnector::default())
}

#[derive(Debug)]
struct RacingConnector(CachingResolver);

impl<In: Transport> Connector<In> for RacingConnector {
    type Out = Either<In, TcpTransport>;

    fn connect(
        &self,
        details: &ConnectionDetails,
        chained: Option<In>,
    ) -> Result<Option<Self::Out>, Error> {
        if let Some(transport) = chained {
            return Ok(Some(Either::A(transport)));
        }
        let key = resolver_key(details.uri);
        let (cached_at, preferred) = self.0.address_history(&key, &details.addrs);
        let addresses = order_addresses(&details.addrs, preferred);
        let deadline = match (details.now, details.timeout.after.is_not_happening()) {
            (_, true) => None,
            (ureq::unversioned::transport::time::Instant::Exact(start), false) => {
                start.checked_add(*details.timeout.after)
            }
            (_, false) => Instant::now().checked_add(*details.timeout.after),
        };
        let no_delay = details.config.no_delay();
        let (address, stream) = match race(addresses, deadline, move |address, remaining| {
            let stream = match remaining {
                Some(remaining) => TcpStream::connect_timeout(&address, remaining)?,
                None => TcpStream::connect(address)?,
            };
            if no_delay {
                stream.set_nodelay(true)?;
            }
            Ok(stream)
        }) {
            Ok(winner) => winner,
            Err(error) => {
                self.0.forget_resolution(&key, cached_at);
                return Err(error);
            }
        };
        self.0.remember_address(key, address);
        let stream = Arc::new(stream);
        let shutdown: Arc<dyn ShutdownHandle> = stream.clone();
        (details.register_shutdown)(Arc::downgrade(&shutdown))?;
        let buffers = LazyBuffers::new(
            details.config.input_buffer_size(),
            details.config.output_buffer_size(),
        );
        Ok(Some(Either::B(TcpTransport::new(stream, buffers))))
    }
}

fn order_addresses(addresses: &[SocketAddr], preferred: Option<SocketAddr>) -> Vec<SocketAddr> {
    let mut ordered = Vec::with_capacity(addresses.len());
    let Some(first) = preferred
        .filter(|preferred| addresses.contains(preferred))
        .or_else(|| addresses.first().copied())
    else {
        return ordered;
    };
    let mut v4 = addresses
        .iter()
        .copied()
        .filter(|a| a.is_ipv4() && *a != first);
    let mut v6 = addresses
        .iter()
        .copied()
        .filter(|a| a.is_ipv6() && *a != first);
    ordered.push(first);
    // Keep each family's resolver order, starting with the family opposite the first address.
    loop {
        let pair = if first.is_ipv4() {
            [v6.next(), v4.next()]
        } else {
            [v4.next(), v6.next()]
        };
        if pair == [None, None] {
            return ordered;
        }
        ordered.extend(pair.into_iter().flatten());
    }
}

fn race<T: Send + 'static>(
    addresses: Vec<SocketAddr>,
    deadline: Option<Instant>,
    connect: impl Fn(SocketAddr, Option<Duration>) -> io::Result<T> + Send + Sync + 'static,
) -> Result<(SocketAddr, T), Error> {
    let remaining = time_left(deadline)?;
    match addresses.as_slice() {
        [] => return Err(Error::HostNotFound),
        [address] => {
            let result = connect(*address, remaining);
            time_left(deadline)?;
            return result
                .map(|socket| (*address, socket))
                .map_err(connect_error);
        }
        _ => {}
    }

    let connect = Arc::new(connect);
    let (send, recv) = mpsc::channel();
    let mut addresses = addresses.into_iter().enumerate().peekable();
    let mut next_attempt = Instant::now();
    let mut latest = 0;
    let mut pending = 0;
    let mut best_error = None;
    loop {
        time_left(deadline)?;
        if Instant::now() >= next_attempt
            && let Some((attempt, address)) = addresses.next()
        {
            latest = attempt;
            next_attempt = Instant::now() + ATTEMPT_DELAY;
            let send = send.clone();
            let connect = connect.clone();
            let thread = std::thread::Builder::new()
                .name("bale-http-connect".into())
                .spawn(move || {
                    let result = time_left(deadline)
                        .and_then(|remaining| connect(address, remaining).map_err(connect_error));
                    // When the receiver is gone, the returned socket is dropped here.
                    let _ = send.send((attempt, address, result));
                });
            match thread {
                Ok(_) => pending += 1,
                Err(error) => {
                    keep_error(&mut best_error, Error::Io(error));
                    next_attempt = Instant::now();
                    continue;
                }
            }
        }
        if pending == 0 {
            return Err(best_error.unwrap_or(Error::ConnectionFailed));
        }
        let delay = if addresses.peek().is_some() {
            next_attempt.saturating_duration_since(Instant::now())
        } else {
            Duration::MAX
        };
        let (attempt, address, result) = match recv
            .recv_timeout(time_left(deadline)?.unwrap_or(Duration::MAX).min(delay))
        {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => unreachable!("sender is still in scope"),
        };
        time_left(deadline)?;
        match result {
            Ok(socket) => return Ok((address, socket)),
            Err(error) => {
                pending -= 1;
                keep_error(&mut best_error, error);
                if attempt == latest {
                    next_attempt = Instant::now();
                }
            }
        }
        if pending == 0 && addresses.peek().is_none() {
            return Err(best_error.unwrap_or(Error::ConnectionFailed));
        }
    }
}

fn time_left(deadline: Option<Instant>) -> Result<Option<Duration>, Error> {
    deadline
        .map(|deadline| {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                Err(Error::Timeout(Timeout::Connect))
            } else {
                Ok(remaining)
            }
        })
        .transpose()
}

fn connect_error(error: io::Error) -> Error {
    match error.kind() {
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => Error::Timeout(Timeout::Connect),
        _ => Error::Io(error),
    }
}

fn keep_error(best: &mut Option<Error>, error: Error) {
    fn rank(error: &Error) -> u8 {
        match error {
            Error::Io(error) => match error.kind() {
                io::ErrorKind::ConnectionRefused => 3,
                io::ErrorKind::HostUnreachable
                | io::ErrorKind::NetworkUnreachable
                | io::ErrorKind::NetworkDown
                | io::ErrorKind::AddrNotAvailable => 2,
                _ => 1,
            },
            _ => 0,
        }
    }
    if best
        .as_ref()
        .is_none_or(|previous| rank(&error) > rank(previous))
    {
        *best = Some(error);
    }
}

pub(crate) fn dial(
    agent: &ureq::Agent,
    uri: &ureq::http::Uri,
    deadline: Instant,
    register_shutdown: impl Fn(std::sync::Weak<dyn ShutdownHandle>) -> Result<(), Error>
    + Send
    + Sync
    + 'static,
) -> Result<ureq::unversioned::transport::TransportAdapter, Error> {
    use ureq::unversioned::resolver::Resolver;
    use ureq::unversioned::transport::{NextTimeout, TransportAdapter, time};
    let resolver = crate::http::shared_resolver();
    let config = agent.config();
    let timeout = || -> Result<NextTimeout, Error> {
        Ok(NextTimeout {
            after: time_left(Some(deadline))?.unwrap_or_default().into(),
            reason: Timeout::Connect,
            ..NextTimeout::default()
        })
    };
    let addrs = if config
        .proxy()
        .is_none_or(|proxy| proxy.is_no_proxy(uri) || proxy.resolve_target())
    {
        resolver.resolve(uri, config, timeout()?)?
    } else {
        resolver.empty()
    };
    let chain = connector(resolver.clone());
    let run_connector = Arc::new(move |details: &ConnectionDetails| {
        chain
            .connect(details, Some(()))?
            .map(Transport::boxed)
            .ok_or(Error::ConnectionFailed)
    });
    let current_time = Arc::new(time::Instant::now);
    let details = ConnectionDetails {
        uri,
        addrs,
        config,
        request_level: false,
        resolver: &resolver,
        now: current_time(),
        timeout: timeout()?,
        current_time: current_time.clone(),
        run_connector: run_connector.clone(),
        register_shutdown: Arc::new(register_shutdown),
    };
    let transport = run_connector(&details)?;
    if details.needs_tls() && !transport.is_tls() {
        return Err(Error::TlsRequired);
    }
    let mut stream = TransportAdapter::new(transport, current_time);
    stream.set_timeout(timeout()?);
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;
    use io::ErrorKind;

    fn v4(port: u16) -> SocketAddr {
        (std::net::Ipv4Addr::LOCALHOST, port).into()
    }

    fn v6(port: u16) -> SocketAddr {
        (std::net::Ipv6Addr::LOCALHOST, port).into()
    }

    #[test]
    fn hanging_first_address_does_not_hold_up_the_second() {
        let started = Instant::now();
        let (release, hold) = mpsc::channel::<()>();
        let hold = std::sync::Mutex::new(hold);
        let actual = race(
            vec![v6(1), v4(1)],
            Some(started + Duration::from_secs(2)),
            move |address, _| {
                if address.is_ipv6() {
                    let _ = hold.lock().unwrap().recv_timeout(Duration::from_secs(2));
                    return Err(ErrorKind::TimedOut.into());
                }
                Ok(())
            },
        );
        drop(release);
        assert_eq!(actual.unwrap().0, v4(1));
        assert!(started.elapsed() >= ATTEMPT_DELAY);
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn a_refusal_starts_the_next_address_without_waiting() {
        let started = Instant::now();
        let actual = race(vec![v6(1), v4(1)], None, |address, _| {
            if address.is_ipv6() {
                Err(ErrorKind::ConnectionRefused.into())
            } else {
                Ok(Instant::now())
            }
        });
        assert!(actual.unwrap().1 - started < ATTEMPT_DELAY);
    }

    #[test]
    fn the_first_address_can_win_after_the_second_starts() {
        let (started, wait) = mpsc::channel();
        let wait = std::sync::Mutex::new(wait);
        let (release, hold) = mpsc::channel::<()>();
        let hold = std::sync::Mutex::new(hold);
        let actual = race(
            vec![v6(1), v4(1)],
            Some(Instant::now() + Duration::from_secs(2)),
            move |address, _| {
                if address.is_ipv6() {
                    wait.lock()
                        .unwrap()
                        .recv_timeout(Duration::from_secs(1))
                        .unwrap();
                } else {
                    started.send(()).unwrap();
                    let _ = hold.lock().unwrap().recv_timeout(Duration::from_secs(2));
                }
                Ok(())
            },
        );
        drop(release);
        assert_eq!(actual.unwrap().0, v6(1));
    }

    #[test]
    fn all_failures_keep_the_most_useful_io_error() {
        use ErrorKind::*;
        for (first, second, expected) in [
            (PermissionDenied, ConnectionAborted, PermissionDenied),
            (PermissionDenied, HostUnreachable, HostUnreachable),
            (NetworkUnreachable, PermissionDenied, NetworkUnreachable),
            (NetworkDown, PermissionDenied, NetworkDown),
            (AddrNotAvailable, PermissionDenied, AddrNotAvailable),
            (ConnectionRefused, HostUnreachable, ConnectionRefused),
            (NetworkUnreachable, ConnectionRefused, ConnectionRefused),
        ] {
            let actual = race::<()>(vec![v6(1), v4(1)], None, move |address, _| {
                Err(if address.is_ipv6() { first } else { second }.into())
            });
            assert!(matches!(actual, Err(Error::Io(error)) if error.kind() == expected));
        }
    }

    #[test]
    fn all_attempts_share_one_deadline() {
        let started = Instant::now();
        let budget = Duration::from_millis(400);
        let (attempted, attempts) = mpsc::channel();
        let (release, hold) = mpsc::channel::<()>();
        let hold = std::sync::Mutex::new(hold);
        let actual = race(
            vec![v6(1), v4(1)],
            Some(started + budget),
            move |address, remaining| {
                attempted.send((address, remaining.unwrap())).unwrap();
                let _ = hold.lock().unwrap().recv_timeout(Duration::from_secs(2));
                Ok(())
            },
        );
        drop(release);
        assert!(matches!(actual, Err(Error::Timeout(Timeout::Connect))));
        assert!(started.elapsed() >= budget);
        assert!(started.elapsed() < Duration::from_millis(650));
        let (address, remaining) = attempts.recv_timeout(Duration::from_secs(1)).unwrap();
        assert_eq!(address, v6(1));
        assert!(remaining <= budget);
        let (address, remaining) = attempts.recv_timeout(Duration::from_secs(1)).unwrap();
        assert_eq!(address, v4(1));
        assert!(remaining <= budget - ATTEMPT_DELAY);
    }

    #[test]
    fn remembered_address_comes_first_and_families_alternate() {
        let addresses = [v6(1), v6(2), v4(1), v4(2), v6(3), v4(3)];
        assert_eq!(
            order_addresses(&addresses, None),
            [v6(1), v4(1), v6(2), v4(2), v6(3), v4(3)],
        );
        let resolver = CachingResolver::default();
        resolver.remember_address("example".into(), v4(2));
        let (_, preferred) = resolver.address_history("example", &addresses);
        assert_eq!(
            order_addresses(&addresses, preferred),
            [v4(2), v6(1), v4(1), v6(2), v4(3), v6(3)],
        );
    }

    #[test]
    fn a_socket_that_connects_late_is_closed() {
        struct DropSignal(mpsc::Sender<()>);
        impl Drop for DropSignal {
            fn drop(&mut self) {
                let _ = self.0.send(());
            }
        }

        let (dropped, closed) = mpsc::channel();
        let (release, hold) = mpsc::channel::<()>();
        let hold = std::sync::Mutex::new(hold);
        let winner = race(
            vec![v6(1), v4(1)],
            Some(Instant::now() + Duration::from_secs(2)),
            move |address, _| {
                if address.is_ipv6() {
                    hold.lock()
                        .unwrap()
                        .recv_timeout(Duration::from_secs(1))
                        .unwrap();
                    Ok(Some(DropSignal(dropped.clone())))
                } else {
                    Ok(None)
                }
            },
        )
        .unwrap();
        assert_eq!(winner.0, v4(1));
        release.send(()).unwrap();
        closed.recv_timeout(Duration::from_secs(1)).unwrap();
    }

    #[test]
    fn localhost_request_reaches_ipv4_only_server() {
        use crate::http::{Pool, with_agent};
        use crate::test_http::{Reply, TestServer};
        let server = TestServer::start(|_| Reply::ok(b"hello".to_vec()));
        let url = server.base.replace("127.0.0.1", "localhost");
        let response = with_agent(Pool::Menus, &url, |agent| agent.get(&url).call()).unwrap();
        assert_eq!(response.into_body().read_to_string().unwrap(), "hello");
    }
}
