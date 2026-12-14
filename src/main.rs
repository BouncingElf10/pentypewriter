mod pen_connection;
mod pen_plotter;
mod glyph_drawer;
mod tui;
mod debug_log;

use std::collections::VecDeque;
use std::io;
use std::sync::{mpsc, Arc, Mutex};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;
use pen_connection::{PenConnection, Result};
use crate::glyph_drawer::{GlyphDrawer, FONTS};
use crate::pen_connection::PlotterError;
use crate::pen_plotter::PenPlotter;
use crate::tui::Tui;

fn main() -> io::Result<()> {
    debug_log::log("started");
    let chars = Arc::new(Mutex::new((VecDeque::new(), VecDeque::new())));
    let plot_chars = Arc::clone(&chars);
    let font = Arc::new(AtomicUsize::new(FONTS.iter().position(|f| f.0 == "merriweather").unwrap()));
    let plot_font = Arc::clone(&font);

    Tui::new(chars, font).run(move || {
        let plot_chars = Arc::clone(&plot_chars);
        let plot_font = Arc::clone(&plot_font);
        let (sender, receiver) = mpsc::channel::<PlotterError>();
        thread::spawn(move || {
            debug_log::log("plot thread started");
            if let Err(e) = plot_loop(plot_chars, plot_font) {
                debug_log::log(format!("plot thread stopped: {e}"));
                let _ = sender.send(e);
            }
        });
        receiver
    })
}

fn plot_loop(chars: Arc<Mutex<(VecDeque<char>, VecDeque<char>)>>, font: Arc<AtomicUsize>) -> Result<()> {
    let plotter = PenConnection::connect()?;
    let mut pen_plotter = PenPlotter::new(plotter);
    let mut glyph_drawer = GlyphDrawer::new(font.load(Ordering::Relaxed));

    loop {
        let next = chars.lock().unwrap().0.front().copied();
        match next {
            Some(c) => {
                glyph_drawer.set_font(font.load(Ordering::Relaxed));
                glyph_drawer.queue(c);
                glyph_drawer.plot_next(&mut pen_plotter)?;
                let queue_empty = {
                    let mut chars = chars.lock().unwrap();
                    chars.0.pop_front();
                    chars.1.push_back(c);
                    chars.0.is_empty()
                };

                if queue_empty {
                    pen_plotter.pen_up()?;
                }
            }
            None => thread::sleep(Duration::from_millis(20)),
        }
    }
}
