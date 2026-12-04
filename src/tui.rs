use std::collections::VecDeque;
use std::sync::{mpsc, Arc, Mutex};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Flex, Layout};
use ratatui::style::Stylize;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, List, ListState, Paragraph, Wrap};
use ratatui::DefaultTerminal;
use crate::debug_log;
use crate::glyph_drawer::FONTS;
use crate::pen_connection::PlotterError;

pub struct Tui {
	terminal: DefaultTerminal,
	chars: Arc<Mutex<(VecDeque<char>, VecDeque<char>)>>,
	error_state: Option<PlotterError>,
	font: Arc<AtomicUsize>,
	font_menu: Option<ListState>,
}

impl Tui {
	pub fn new(chars: Arc<Mutex<(VecDeque<char>, VecDeque<char>)>>, font: Arc<AtomicUsize>) -> Self {
		let terminal = ratatui::init();
		Self { terminal, chars, error_state: None, font, font_menu: None }
	}

	pub fn run(&mut self, spawn_plotter: impl Fn() -> mpsc::Receiver<PlotterError>) -> std::io::Result<()> {
		let result = self.run_inner(spawn_plotter);
		ratatui::restore();
		result
	}

	fn run_inner(&mut self, spawn_plotter: impl Fn() -> mpsc::Receiver<PlotterError>) -> std::io::Result<()> {
		let mut reciever = spawn_plotter();
		loop {
			if let Ok(err) = reciever.try_recv() {
				debug_log::log(format!("error shown in TUI: {err}"));
				self.error_state = Some(err);
			}

			self.terminal.draw(|frame| {
				let [main_area, help_area] =
					Layout::vertical([Constraint::Min(3), Constraint::Length(1)])
						.areas(frame.area());

				if let Some(err) = &self.error_state {
					let block = Block::bordered().title(" Error ".bold()).red();
					let inner = block.inner(main_area);
					let text = err.to_string();
					let lines = text.len().div_ceil(inner.width.max(1) as usize) as u16;
					let [text_area] = Layout::vertical([Constraint::Length(lines)])
						.flex(Flex::Center)
						.areas(inner);
					frame.render_widget(block, main_area);
					frame.render_widget(Paragraph::new(text).centered().wrap(Wrap { trim: true }), text_area);
					frame.render_widget(Paragraph::new("    R: retry   Esc / Ctrl+C: quit").dark_gray(), help_area);
				} else if let Some(state) = &mut self.font_menu {
					let list = List::new(FONTS.iter().map(|f| f.0))
						.block(Block::bordered().title(" Font ".bold()))
						.highlight_symbol("> ")
						.highlight_style(ratatui::style::Style::new().yellow());
					frame.render_stateful_widget(list, main_area, state);
					frame.render_widget(Paragraph::new("    Up/Down: move   Enter: select   Esc: back").dark_gray(), help_area);
				} else {
					let spans: Vec<Span> = {
						let chars = self.chars.lock().unwrap();
						chars.1.iter().map(|c| Span::raw(c.to_string()).green())
							.chain(chars.0.iter().enumerate().map(|(i, c)| {
								let span = Span::raw(c.to_string());
								if i == 0 { span.yellow() } else { span.white() }
							}))
							.collect()
					};
					let input_box = Paragraph::new(Line::from(spans))
						.block(Block::bordered().title(" Typed ".bold()));

					let help = Paragraph::new("    Backspace: delete   Tab: font   Esc / Ctrl+C: quit").dark_gray();

					frame.render_widget(input_box, main_area);
					frame.render_widget(help, help_area);
				}})?;

			if event::poll(Duration::from_millis(16))? {
				if let Event::Key(key) = event::read()? {
					if key.kind != KeyEventKind::Press {
						continue;
					}
					if let Some(state) = &mut self.font_menu {
						match key.code {
							KeyCode::Up => state.select_previous(),
							KeyCode::Down => state.select_next(),
							KeyCode::Enter => {
								self.font.store(state.selected().unwrap().min(FONTS.len() - 1), Ordering::Relaxed);
								self.font_menu = None;
							}
							KeyCode::Esc => self.font_menu = None,
							_ => {}
						}
						continue;
					}
					match key.code {
						KeyCode::Esc => return Ok(()),
						KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
							return Ok(())
						}
						KeyCode::Char('r') if self.error_state.is_some() => {
							debug_log::log("reset requested (retry)");
							self.error_state = None;
							reciever = spawn_plotter();
						}
						_ if self.error_state.is_some() => {}
						KeyCode::Tab => {
							self.font_menu = Some(ListState::default().with_selected(Some(self.font.load(Ordering::Relaxed))));
						}
						KeyCode::Char(c) => {
							self.chars.lock().unwrap().0.push_back(c);
						},
						KeyCode::Backspace => {
							let mut chars = self.chars.lock().unwrap();
							if chars.0.len() > 1 {
								chars.0.pop_back();
							}
						}
						_ => {}
					}
				}
			}
		}
	}
}