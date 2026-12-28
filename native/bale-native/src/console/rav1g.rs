//! rav1g.dll, which decodes AV1 on the graphics chip (owner, 2026-11-26: the AV1 decoder of every build). Each build packages the
//! release of scripts/rav1g.json, and FFmpegInteropX loads it. Once per process Bale checks it as FFmpegInteropX will, short of
//! making its D3D12 device, and lets go of it again. Only a usable library gets rav1g's 2160p60 AV1 claim and its films;
//! otherwise AV1 stays on dav1d at 1080p60.
//!
//! Its first film also has to wait for that device and about 99 programs of the graphics chip: some 6.5 s and 77 MiB on a Series
//! X. FFmpegInteropX makes them ahead when it is asked: a Home at rest does when a title on it is AV1 (owner, 2026-12-22), else a
//! title's page whose version will play on rav1g (owner, 2026-11-26). Once per process, never at the app's start, with an
//! unusable library or while a film runs: its threads would only compete with the film.

use std::sync::atomic::Ordering;
use std::thread;

use bale_core::av1_decoder::{
    HomePrewarmArgs, HomeTitle, LibraryArgs, LibraryStatus, PrepareArgs, PrewarmArgs,
    library_status, prewarm_candidate, prewarm_home, prewarm_prepare, prewarm_prepare_supported,
    prewarm_result, prewarm_supported,
};
use bale_core::models::FileVersion;

use super::Console;
use super::system::{Av1Switches, Missing};

impl Console {
    /// The package has rav1g.dll.
    pub fn has_rav1g(&self) -> bool {
        *self.has_rav1g.get_or_init(|| self.system.has_rav1g())
    }

    pub(super) fn begin_rav1g(&'static self) {
        self.rav1g.begin(
            || {
                let status = self.check_rav1g();
                self.log(&format!("player: {}", status.detail));
                status
            },
            || LibraryStatus {
                usable: false,
                detail: "rav1g.dll check failed".to_owned(),
            },
        );
    }

    fn check_rav1g(&self) -> LibraryStatus {
        // It is made and measured for Series consoles. Elsewhere nothing of it is claimed, so it isn't even loaded.
        if !self.software_video() {
            return LibraryStatus {
                usable: false,
                detail: "rav1g.dll not checked (no software video on this console)".to_owned(),
            };
        }
        let mut found = LibraryArgs {
            present: self.has_rav1g(),
            loaded: false,
            missing_export: None,
            abi_version: None,
        };
        if found.present {
            match self.system.look_at_rav1g() {
                Ok(library) => {
                    found.loaded = true;
                    found.missing_export = library.missing_export.map(str::to_owned);
                    found.abi_version = library.abi_version;
                }
                Err(code) => {
                    self.log(&format!(
                        "player: rav1g.dll LoadPackagedLibrary error {code}"
                    ));
                }
            }
        }
        library_status(&found)
    }

    /// Not while the check still runs: dav1d is the safe choice then.
    pub fn is_rav1g_usable(&self) -> bool {
        self.rav1g.known().is_some_and(|status| status.usable)
    }

    /// For the log and the player's figures.
    pub fn rav1g_detail(&self) -> &str {
        let status = self.rav1g.known();
        status.map_or("rav1g.dll check pending", |status| &status.detail)
    }

    // ---- Ahead of its first film

    pub fn is_rav1g_warm(&self) -> bool {
        self.is_rav1g_warm.load(Ordering::Acquire)
    }

    /// The page of a title shows this file of it. UI thread.
    pub fn warm_rav1g_for_title(&'static self, versions: Vec<FileVersion>, file: Option<String>) {
        if self.is_rav1g_warm() {
            return;
        }
        let display = self.display_facts();
        self.warm_rav1g(move |av1, library_usable, software_video| {
            let question = PrewarmArgs {
                selected: decoder_name(av1),
                rav1g_claim: av1.claims_rav1g,
                library_usable,
                software_video,
                file: file.clone(),
            };
            let prepare = PrepareArgs {
                file,
                display_width: display.width,
                display_height: display.height,
                sdr_display: display.is_sdr,
            };
            prewarm_candidate(&question, &versions).then(|| prewarm_prepare(&prepare, &versions))
        });
    }

    /// Home rests, and this is the first AV1 title on it. Everything is made ready, since nobody knows yet what will be played,
    /// beginning with what this title needs. UI thread.
    pub fn warm_rav1g_for_home(&'static self, title: Option<HomeTitle>) {
        if self.is_rav1g_warm() || title.is_none() {
            return;
        }
        let display = self.display_facts();
        self.warm_rav1g(move |av1, library_usable, software_video| {
            let question = HomePrewarmArgs {
                selected: decoder_name(av1),
                library_usable,
                software_video,
                title,
                display_width: display.width,
                display_height: display.height,
                sdr_display: display.is_sdr,
            };
            prewarm_home(&question).map(Some)
        });
    }

    /// `wants` says whether to at all and, if so, which programs come first; None: all as they come.
    fn warm_rav1g(
        &'static self,
        wants: impl FnOnce(Av1Switches, bool, bool) -> Option<Option<u32>> + Send + 'static,
    ) {
        let run = move || {
            self.begin_rav1g();
            let is_usable = self.rav1g.wait().usable;
            let wanted = wants(self.system.av1(), is_usable, self.software_video());
            let Some(prepare) = wanted.filter(|_| !self.system.film_runs()) else {
                return;
            };
            if !self.is_rav1g_warm.swap(true, Ordering::AcqRel) {
                self.ask_for_rav1g(prepare);
            }
        };
        self.aside("rav1g prewarm", run);
    }

    /// The debug server's `av1-decoder rav1g`: at once, whatever plays.
    #[cfg(any(test, feature = "debug-probes"))]
    pub fn warm_rav1g_now(&'static self) {
        self.is_rav1g_warm.store(true, Ordering::Release);
        self.aside("rav1g prewarm", || self.ask_for_rav1g(None));
    }

    fn ask_for_rav1g(&self, prepare: Option<u32>) {
        let said = if !prewarm_supported(&self.wrapper) {
            "unavailable (wrapper before 2.1.0-bale.48)".to_owned()
        } else if !self.has_rav1g() {
            "skipped (rav1g.dll not packaged)".to_owned()
        } else {
            let prepare = prepare.filter(|_| prewarm_prepare_supported(&self.wrapper));
            match (self.system.warm_rav1g(prepare), prepare) {
                (Ok(code), Some(bits)) => {
                    let result = prewarm_result(code);
                    format!("{result} prepare=0x{bits:08X} (return {code})")
                }
                (Ok(code), None) => format!("{} (return {code})", prewarm_result(code)),
                (Err(Missing::Function), _) => {
                    "unavailable (no export in FFmpegInteropX.dll)".to_owned()
                }
                (Err(Missing::Library), _) => "failed (DllNotFoundException)".to_owned(),
            }
        };
        self.log(&format!("player: rav1g prewarm {said}"));
    }

    /// Runs `work` on a thread of its own.
    pub(super) fn aside(&self, what: &str, work: impl FnOnce() + Send + 'static) {
        let thread = thread::Builder::new().name("bale-console".into());
        if let Err(error) = thread.spawn(work) {
            self.log(&format!("player: {what} failed ({})", error.kind()));
        }
    }
}

fn decoder_name(av1: Av1Switches) -> String {
    if av1.uses_rav1g { "rav1g" } else { "dav1d" }.to_owned()
}
