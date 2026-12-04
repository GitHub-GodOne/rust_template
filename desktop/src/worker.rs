use std::{
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    thread,
};

use anyhow::{Result, anyhow};
use eframe::egui;

use crate::api::Server;

type Job = Box<dyn FnOnce(&mut Option<Server>) + Send>;

/// Serializing API work also serializes rotating refresh tokens and server switches.
pub struct Worker {
    jobs: Sender<Job>,
    ctx: egui::Context,
}
pub struct Task<T>(Receiver<Result<T>>);

impl Worker {
    pub fn new(ctx: egui::Context) -> Result<Self> {
        let (jobs, queue) = mpsc::channel::<Job>();
        thread::Builder::new()
            .name("desktop-api".into())
            .spawn(move || {
                let mut server = None;
                for job in queue {
                    job(&mut server);
                }
            })?;
        Ok(Self { jobs, ctx })
    }

    pub fn submit<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Option<Server>) -> Result<T> + Send + 'static,
    ) -> Task<T> {
        let (tx, rx) = mpsc::channel();
        let ctx = self.ctx.clone();
        let _ = self.jobs.send(Box::new(move |server| {
            let _ = tx.send(f(server));
            ctx.request_repaint();
        }));
        Task(rx)
    }

    pub fn request<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Server) -> Result<T> + Send + 'static,
    ) -> Task<T> {
        self.submit(move |slot| f(slot.as_mut().ok_or_else(|| anyhow!("请先连接服务器"))?))
    }
}

impl<T> Task<T> {
    pub fn poll(slot: &mut Option<Self>) -> Option<Result<T>> {
        let result = match slot.as_ref()?.0.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(anyhow!("网络工作线程已结束")),
        };
        *slot = None;
        Some(result)
    }
}
