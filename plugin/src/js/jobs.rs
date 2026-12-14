//! A frame-driven Boa executor. The pinned driver owns its context and the
//! futures borrowing it. Dropping the driver cancels pending work before the
//! context goes away. A frame polls outstanding I/O without waiting for it.

use super::{JsCommand, JsEngineClient, JsErrorSource, error_report::format_js_error};
use boa_engine::context::time::JsInstant;
use boa_engine::job::{GenericJob, Job, JobExecutor, NativeAsyncJob, PromiseJob, TimeoutJob};
use boa_engine::{Context, JsResult};
use futures_util::FutureExt;
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::future::{Future, poll_fn};
use std::rc::Rc;
use std::task::{Poll, Waker};

#[derive(Default)]
pub(super) struct FrameJobs {
    promises: RefCell<VecDeque<PromiseJob>>,
    generic: RefCell<VecDeque<GenericJob>>,
    asynchronous: RefCell<Vec<NativeAsyncJob>>,
    timers: RefCell<BTreeMap<JsInstant, VecDeque<TimeoutJob>>>,
}

impl JobExecutor for FrameJobs {
    fn enqueue_job(self: Rc<Self>, job: Job, context: &mut Context) {
        match job {
            Job::PromiseJob(j) => self.promises.borrow_mut().push_back(j),
            Job::GenericJob(j) => self.generic.borrow_mut().push_back(j),
            Job::AsyncJob(j) => self.asynchronous.borrow_mut().push(j),
            Job::TimeoutJob(j) => {
                let due = context.clock().now() + j.timeout();
                self.timers
                    .borrow_mut()
                    .entry(due)
                    .or_default()
                    .push_back(j);
            }
            _ => log::warn!("Unsupported Boa job"),
        }
    }

    // Extensions can request a synchronous checkpoint. Async work stays with
    // the driver so futures can borrow the same context across multiple frames.
    fn run_jobs(self: Rc<Self>, context: &mut Context) -> JsResult<()> {
        for _ in 0..MAX_JOBS {
            if !self.run_one(context)? {
                break;
            }
        }
        Ok(())
    }
}

const MAX_JOBS: usize = 1024;

impl FrameJobs {
    fn run_one(&self, ctx: &mut Context) -> JsResult<bool> {
        // Release queue borrows before invoking callbacks. They can schedule
        // more jobs, including zero-delay timers with the same deadline.
        let promise = self.promises.borrow_mut().pop_front();
        if let Some(job) = promise {
            job.call(ctx)?;
            return Ok(true);
        }
        let generic = self.generic.borrow_mut().pop_front();
        if let Some(job) = generic {
            job.call(ctx)?;
            return Ok(true);
        }
        let timer = {
            let mut timers = self.timers.borrow_mut();
            let Some(mut entry) = timers.first_entry() else {
                return Ok(false);
            };
            if *entry.key() > ctx.clock().now() {
                return Ok(false);
            }
            let job = entry.get_mut().pop_front().expect("nonempty timer bucket");
            if entry.get().is_empty() {
                entry.remove();
            }
            job
        };
        if !timer.is_cancelled() {
            timer.call(ctx)?;
        }
        Ok(true)
    }
}

/// Poll once per command, including the frame tick. Pending I/O is polled on
/// the next tick, so a stalled server cannot block keyboard input or shutdown.
pub(super) fn driver<'a>(
    mut context: Context,
    client: JsEngineClient,
    mut dispatch: impl FnMut(&mut Context, JsCommand) + 'a,
) -> impl FnMut(JsCommand) + 'a {
    let jobs = context
        .downcast_job_executor::<FrameJobs>()
        .expect("installed by JsEngineBuilder");
    let slot = Rc::new(RefCell::new(None));
    let commands = slot.clone();
    let mut pump = Box::pin(async move {
        let cell = RefCell::new(&mut context);
        let mut pending = VecDeque::new();
        let mut waiting = VecDeque::new();
        poll_fn(|cx| {
            let cmd = commands.borrow_mut().take().expect("one command per poll");
            dispatch(&mut cell.borrow_mut(), cmd);
            let result: JsResult<()> = (|| {
                pending.append(&mut waiting);
                for _ in 0..MAX_JOBS {
                    pending.extend(
                        jobs.asynchronous
                            .take()
                            .into_iter()
                            .map(|job| job.call(&cell)),
                    );
                    // Poll each stalled future only once per tick. Give ready
                    // callbacks a turn even when there are many requests.
                    let polled = if let Some(mut job) = pending.pop_front() {
                        match job.poll_unpin(cx) {
                            Poll::Ready(res) => {
                                res?;
                            }
                            Poll::Pending => waiting.push_back(job),
                        }
                        true
                    } else {
                        false
                    };
                    if !jobs.run_one(&mut cell.borrow_mut())? && !polled {
                        break;
                    }
                }
                Ok(())
            })();
            if let Err(err) = result {
                let (message, stack) = format_js_error(&err, &mut cell.borrow_mut());
                client
                    .reporter
                    .report_message(JsErrorSource::Job, message, stack);
            }
            cell.borrow_mut().clear_kept_objects();
            Poll::<()>::Pending
        })
        .await
    });
    move |cmd| {
        slot.replace(Some(cmd));
        let mut cx = std::task::Context::from_waker(Waker::noop());
        let _ = pump.as_mut().poll(&mut cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use boa_engine::context::time::FixedClock;
    use boa_engine::{JsString, Source};
    #[cfg(all(feature = "fetch", not(target_arch = "wasm32")))]
    use std::time::Duration;

    #[test]
    fn timers_with_the_same_deadline_preserve_order_and_cancellation() {
        let clock = Rc::new(FixedClock::from_millis(0));
        let mut context = Context::builder()
            .clock(clock.clone())
            .job_executor(Rc::new(FrameJobs::default()))
            .build()
            .unwrap();
        boa_runtime::register(
            (boa_runtime::extensions::TimeoutExtension {},),
            None,
            &mut context,
        )
        .unwrap();
        context
            .eval(Source::from_bytes(
                r#"
            let order = '';
            setTimeout(() => order += 'a', 10);
            const cancelled = setTimeout(() => order += 'b', 10);
            setTimeout(() => order += 'c', 10);
            clearTimeout(cancelled);
        "#,
            ))
            .unwrap();
        for (step, expected) in [(9, ""), (1, "ac"), (10, "ac")] {
            clock.forward(step);
            context.run_jobs().unwrap();
            assert_eq!(
                context
                    .eval(Source::from_bytes("order"))
                    .unwrap()
                    .as_string(),
                Some(JsString::from(expected))
            );
        }
    }

    #[cfg(all(feature = "fetch", not(target_arch = "wasm32")))]
    #[test]
    fn pending_http_does_not_block_script_commands() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::time::Instant;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let js = crate::js::JsEngineBuilder::new()
            .build()
            .unwrap()
            .start()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let tick = || {
            assert!(
                Instant::now() < deadline,
                "JS stalled: {:?}",
                js.error_reporter().latest()
            );
            js.flush_event_loop();
            std::thread::sleep(Duration::from_millis(2));
        };
        js.execute(format!("fetch('http://{}/').then(() => __react_report_error('finished')).catch(e => __react_report_error(String(e)))", listener.local_addr().unwrap()));
        let mut stream = loop {
            if let Ok((stream, _)) = listener.accept() {
                break stream;
            }
            tick();
        };
        stream.set_nonblocking(true).unwrap();
        let mut buf = [0; 2048];
        while !matches!(stream.read(&mut buf), Ok(n) if n > 0) {
            tick();
        }
        let next_message = || loop {
            if let Some(record) = js.error_reporter().take() {
                break record.message;
            }
            tick();
        };
        js.execute("__react_report_error('responsive')");
        assert_eq!(next_message(), "responsive");
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n")
            .unwrap();
        assert_eq!(next_message(), "finished");
        js.shutdown();
    }
}
