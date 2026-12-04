use std::collections::VecDeque;
use ttf_parser::{Face, OutlineBuilder};
use crate::glyph_drawer::DrawCommand::{Close, CurveTo, LineTo, MoveTo, QuadTo};
use crate::pen_connection::PlotterError;
use crate::pen_plotter::PenPlotter;

macro_rules! fonts {
	($($name:ident),*) => {
		pub const FONTS: &[(&str, &[u8])] = &[$((stringify!($name), include_bytes!(concat!("font/", stringify!($name), ".ttf")))),*];
	};
}

fonts!(
	arial, bangers, baskerville, bauhaus, blackadder, brush_script, bungee_shade, butcherman, caveat,
	chiller, cinzel, codystar, comic_neue, comic_sans, consolas, courier, courier_prime, creepster,
	curlz, dancing_script, eater, ewert, fascinate, fira_code, fraktur, frijole, garamond, georgia,
	gigi, great_vibes, harlow, henny_penny, impact, jetbrains, jokerman, kunstler, lato, lobster,
	lobster_two, londrina_sketch, macondo, magneto, merriweather, metal_mania, mistral, monoton,
	nosifer, old_english, open_sans, oswald, pacifico, papyrus, parchment, permanent_marker,
	pirata_one, playfair, press_start, ravie, rye, sancreek, segoe_script, shadows_into_light,
	showcard, snap, special_elite, stencil, times, typewriter, uncial, verdana, vivaldi, vt323,
	wingdings
);

enum DrawCommand {
	MoveTo(f32, f32),
	LineTo(f32, f32),
	QuadTo(f32, f32, f32, f32),
	CurveTo(f32, f32, f32, f32, f32, f32),
	Close,
}

impl OutlineBuilder for DrawQueue {
	fn move_to(&mut self, x: f32, y: f32) { self.queue.push(MoveTo(x, y)); }
	fn line_to(&mut self, x: f32, y: f32) { self.queue.push(LineTo(x, y)); }
	fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) { self.queue.push(QuadTo(x1, y1, x, y)); }
	fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
		self.queue.push(CurveTo(x1, y1, x2, y2, x, y));
	}
	fn close(&mut self) { self.queue.push(Close); }
}

fn glyph_svg(face: &Face, c: char) -> Option<DrawQueue> {
	let id = face.glyph_index(c)?;
	let advance = face.glyph_hor_advance(id)? as i32;
	let mut path = DrawQueue { queue: vec![], width: advance };
	let _ = face.outline_glyph(id, &mut path);
	Some(path)
}

pub struct DrawQueue {
	queue: Vec<DrawCommand>,
	width: i32,
}

pub struct GlyphDrawer {
	face: Face<'static>,
	queue: VecDeque<DrawQueue>,
}

impl GlyphDrawer {
	pub fn new(font: usize) -> Self {
		Self { face: Face::parse(FONTS[font].1, 0).unwrap(), queue: vec![].into() }
	}

	pub fn set_font(&mut self, font: usize) {
		self.face = Face::parse(FONTS[font].1, 0).unwrap();
	}

	pub fn queue(&mut self, char: char) {
		if let Some(queue) = glyph_svg(&self.face, char) {
			self.queue.push_back(queue);
		}
	}

	pub fn plot_next(&mut self, pen_plotter: &mut PenPlotter) -> Result<(), PlotterError> {
		if let Some(queue) = self.queue.pop_front() {
			for command in queue.queue {
				match command {
					MoveTo(x, y) => pen_plotter.move_to(x as i32, y as i32)?,
					LineTo(x, y) => pen_plotter.line_to(x as i32, y as i32)?,
					QuadTo(x1, y1, x, y) => pen_plotter.quad_to(x1 as i32, y1 as i32, x as i32, y as i32)?,
					CurveTo(x1, y1, x2, y2, x, y) => pen_plotter.curve_to(x1 as i32, y1 as i32, x2 as i32, y2 as i32, x as i32, y as i32)?,
					Close => pen_plotter.close()?,
				}
			}
			pen_plotter.new_char(queue.width)?;
		}
		Ok(())
	}
}