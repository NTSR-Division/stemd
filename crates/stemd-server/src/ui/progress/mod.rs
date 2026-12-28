//! Progress outside the window: a percentage in the window title and a bar on the app's icon.
//!
//! ```text
//! dock      macOS    the Dock icon
//! taskbar   Windows  the taskbar button
//! launcher  Linux    the launcher icon, on desktops with the Unity launcher API
//! ```

#[cfg(target_os = "macos")]
mod dock;
#[cfg(target_os = "linux")]
mod launcher;
#[cfg(windows)]
mod taskbar;

use std::sync::Arc;

use eframe::egui;

use crate::drops::{Dropped, State};
use crate::launch::Stage;
use crate::queue::ClientJob;
use crate::state::AppState;
use crate::switch::SwitchState;

#[cfg(target_os = "macos")]
use dock::Icon;
#[cfg(target_os = "linux")]
use launcher::Icon;
#[cfg(windows)]
use taskbar::Icon;

use super::status::whole_percent;
use super::theme::DOT;

/// The progress last shown, and the icon that shows it.
#[derive(Default)]
pub struct Indicator {
    percent: Option<u8>,
    icon: Icon,
}

impl Indicator {
    /// Show `fraction`, or clear the progress when it is `None`.
    pub fn show(&mut self, ctx: &egui::Context, frame: &eframe::Frame, fraction: Option<f32>) {
        let percent = fraction.map(whole_percent);
        if percent == self.percent {
            return;
        }
        self.percent = percent;
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title(percent)));
        self.icon.set(frame, percent);
    }
}

/// The window title, such as `42% · Stemd`.
fn title(percent: Option<u8>) -> String {
    match percent {
        Some(percent) => format!("{percent}%{DOT}{}", super::TITLE),
        None => super::TITLE.to_owned(),
    }
}

/// The progress of the model download at startup.
pub fn of_startup(stage: &Stage) -> Option<f32> {
    match stage {
        Stage::Downloading { done, total, .. } => downloaded(*done, *total),
        _ => None,
    }
}

/// The progress of the drops in `batch`, else of a model download, else of the running client job.
pub fn of_server(state: &AppState, batch: &[Arc<Dropped>]) -> Option<f32> {
    of_drops(batch)
        .or_else(|| match state.switcher.state() {
            SwitchState::Downloading { done, total, .. } => downloaded(done, total),
            _ => None,
        })
        .or_else(|| of_jobs(&state.queue.client_jobs()))
}

/// The progress of the running job, which `jobs` lists first.
fn of_jobs(jobs: &[ClientJob]) -> Option<f32> {
    let running = jobs.first().filter(|job| job.running)?;
    Some(running.progress.fraction)
}

/// The mean progress of `batch`, where an ended drop counts as 1. `None` when no drop is running.
fn of_drops(batch: &[Arc<Dropped>]) -> Option<f32> {
    let mut running = false;
    let mut sum = 0.0;
    for drop in batch {
        sum += match drop.state() {
            State::Reading => {
                running = true;
                0.0
            }
            State::Working(progress) => {
                running = true;
                progress.fraction
            }
            State::Done(_) | State::Failed(_) => 1.0,
        };
    }
    running.then(|| sum / batch.len() as f32)
}

fn downloaded(done: u64, total: u64) -> Option<f32> {
    (total > 0).then(|| done as f32 / total as f32)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use stemd_core::{Progress, Stage as Step};

    use super::super::Window;
    use super::super::globe::Motion;
    use super::*;
    use crate::models::Preset;

    fn separating(fraction: f32) -> Progress {
        Progress {
            fraction,
            ..Progress::new(Step::Separating)
        }
    }

    /// A drop with `fraction` of its work done.
    fn drop_at(fraction: f32) -> Arc<Dropped> {
        Dropped::working("track", separating(fraction))
    }

    #[test]
    fn the_title_carries_the_percentage() {
        assert_eq!(title(Some(42)), "42% · Stemd");
        assert_eq!(title(None), "Stemd");
    }

    #[test]
    fn a_batch_averages_its_drops() {
        let done = Dropped::finished("one", Path::new("/Music"), 3);
        let (half, queued) = (drop_at(0.5), drop_at(0.0));
        assert_eq!(of_drops(&[]), None);
        assert_eq!(of_drops(&[Arc::clone(&done)]), None, "nothing is running");
        assert_eq!(of_drops(&[Arc::clone(&half)]), Some(0.5));
        assert_eq!(of_drops(&[done, half, queued]), Some(0.5));
    }

    #[test]
    fn a_batch_grows_without_a_frame() {
        let state = crate::testkit::state();
        let mut window = Window::new(Arc::clone(&state), Motion::default(), None);
        window.batch = vec![Dropped::finished("old", Path::new("/Music"), 3)];
        state
            .drops
            .remember(Dropped::working("one", separating(0.0)));
        assert_eq!(window.gather_batch().len(), 1, "a new batch starts");
        state
            .drops
            .remember(Dropped::working("two", separating(0.0)));
        assert_eq!(window.gather_batch().len(), 2);
    }

    #[test]
    fn a_failed_drop_counts_as_ended() {
        let failed = Dropped::failed("one");
        assert_eq!(of_drops(&[Arc::clone(&failed)]), None);
        assert_eq!(of_drops(&[failed, drop_at(0.0)]), Some(0.5));
    }

    #[test]
    fn only_a_running_client_job_shows() {
        let job = |running| ClientJob {
            number: 1,
            running,
            progress: separating(0.25),
            protocol_1: false,
        };
        assert_eq!(of_jobs(&[]), None);
        assert_eq!(of_jobs(&[job(false)]), None, "the job is waiting");
        assert_eq!(of_jobs(&[job(true), job(false)]), Some(0.25));
    }

    #[test]
    fn a_download_shows_once_its_size_is_known() {
        let stage = |total| Stage::Downloading {
            preset: Preset::Fast,
            file: String::new(),
            done: 50,
            total,
        };
        assert_eq!(of_startup(&stage(200)), Some(0.25));
        assert_eq!(of_startup(&stage(0)), None);
        assert_eq!(of_startup(&Stage::Starting), None);
    }

    #[test]
    fn an_idle_server_shows_no_progress() {
        let state = crate::testkit::state();
        assert_eq!(of_server(&state, &[]), None);
        assert_eq!(of_server(&state, &[drop_at(0.5)]), Some(0.5));
    }
}
