use kurbo::Point;
use crate::pen_connection::{PenConnection, PlotterError};

pub struct PenPlotter {
	connection: PenConnection,
	offset: (i32, i32),
	cursor: (i32, i32),
	contour_start: (i32, i32),
	contour: Vec<(i32, i32)>,
	pen_is_down: Option<bool>,
}

pub type Result<T> = std::result::Result<T, PlotterError>;

const DEFAULT_STEP_DURATION: i32 = 1;
const MAX_MOVE_DURATION: i32 = 500;
const SLOWDOWN: f64 = 0.8;

impl PenPlotter {
	pub fn new(connection: PenConnection) -> Self {
		Self { connection, offset: (0, 0), cursor: (0, 0), contour_start: (0, 0), contour: vec![], pen_is_down: None }
	}

	pub fn move_to(&mut self, x: i32, y: i32) -> Result<()> {
		self.pen_up()?;
		self.contour_start = (x, y);
		self.goto(x, y)?;
		self.contour = vec![(x, y)];
		Ok(())
	}

	pub fn line_to(&mut self, x: i32, y: i32) -> Result<()> {
		self.pen_down()?;
		self.goto(x, y)
	}

	pub fn quad_to(&mut self, x1: i32, y1: i32, x2: i32, y2: i32) -> Result<()> {
		let start = self.glyph_pos();
		let path = [
			kurbo::PathEl::MoveTo(start),
			kurbo::PathEl::QuadTo(Point::new(x1 as f64, y1 as f64), Point::new(x2 as f64, y2 as f64)),
		];
		self.draw_flattened(path)
	}

	pub fn curve_to(&mut self, x1: i32, y1: i32, x2: i32, y2: i32, x3: i32, y3: i32) -> Result<()> {
		let start = self.glyph_pos();
		let path = [
			kurbo::PathEl::MoveTo(start),
			kurbo::PathEl::CurveTo(Point::new(x1 as f64, y1 as f64), Point::new(x2 as f64, y2 as f64), Point::new(x3 as f64, y3 as f64)),
		];
		self.draw_flattened(path)
	}

	pub fn close(&mut self) -> Result<()> {
		let (x, y) = self.contour_start;
		self.line_to(x, y)?;

		let points = std::mem::take(&mut self.contour);
		let perimeter: f64 = points.windows(2).map(|w| dist(w[0], w[1])).sum();
		if perimeter == 0.0 {
			return Ok(());
		}
		let mut segment = 0;
		self.retrace(&points, &mut segment, 300.0 / SLOWDOWN)?;
		self.connection.send("SP,1")?;
		self.pen_is_down = Some(false);
		self.retrace(&points, &mut segment, 300.0 / SLOWDOWN)
	}

	fn retrace(&mut self, points: &[(i32, i32)], segment: &mut usize, mut distance: f64) -> Result<()> {
		let segments = points.len() - 1;
		while distance > 0.0 {
			let here = (self.cursor.0 - self.offset.0, self.cursor.1 - self.offset.1);
			let target = points[*segment + 1];
			let len = dist(here, target);
			if len > distance {
				let t = distance / len;
				let x = here.0 + ((target.0 - here.0) as f64 * t).round() as i32;
				let y = here.1 + ((target.1 - here.1) as f64 * t).round() as i32;
				return self.goto(x, y);
			}
			self.goto(target.0, target.1)?;
			distance -= len;
			*segment = (*segment + 1) % segments;
		}
		Ok(())
	}

	fn glyph_pos(&self) -> Point {
		Point::new((self.cursor.0 - self.offset.0) as f64, (self.cursor.1 - self.offset.1) as f64)
	}

	fn draw_flattened(&mut self, path: [kurbo::PathEl; 2]) -> Result<()> {
		let mut segments: Vec<kurbo::PathEl> = vec![];
		kurbo::flatten(path, 1.0, |el| segments.push(el));
		self.pen_down()?;
		for segment in segments {
			if let kurbo::PathEl::LineTo(point) = segment {
				self.goto(point.x.round() as i32, point.y.round() as i32)?;
			}
		}
		Ok(())
	}

	fn goto(&mut self, x: i32, y: i32) -> Result<()> {
		let target = (x + self.offset.0, y + self.offset.1);
		let delta = (target.0 - self.cursor.0, target.1 - self.cursor.1);
		self.cursor = target;
		if delta != (0, 0) {
			if self.pen_is_down == Some(true) {
				self.contour.push((x, y));
			}
			self.step(delta.0, delta.1)?;
		}
		Ok(())
	}

	pub fn new_char(&mut self, offset: i32) -> Result<()> {
		self.offset = (self.offset.0 + offset, self.offset.1);
		Ok(())
	}

	pub fn step(&mut self, step_x: i32, step_y: i32) -> Result<()> {
		let length = ((step_x as f64).hypot(step_y as f64) * SLOWDOWN).round() as i32;
		let duration = length.max(1) * DEFAULT_STEP_DURATION;
		let (dx, dy) = (step_x, -step_y);
		let (motor_1, motor_2) = (dx + dy, dx - dy);
		let chunks = (duration + MAX_MOVE_DURATION - 1) / MAX_MOVE_DURATION;
		let (mut done_1, mut done_2, mut done_t) = (0, 0, 0);
		for i in 1..=chunks {
			let (m1, m2, t) = (motor_1 * i / chunks, motor_2 * i / chunks, duration * i / chunks);
			self.connection.send(format!("SM,{},{},{}", t - done_t, m1 - done_1, m2 - done_2).as_str())?;
			(done_1, done_2, done_t) = (m1, m2, t);
		}
		Ok(())
	}

	pub fn enable(&mut self) -> Result<()> {
		self.connection.send("EM,1,1")?;
		Ok(())
	}

	pub fn disable(&mut self) -> Result<()> {
		self.connection.send("EM,0,0")?;
		Ok(())
	}

	pub fn pen_down(&mut self) -> Result<()> {
		if self.pen_is_down != Some(true) {
			self.connection.send("SP,0")?;
			self.pen_is_down = Some(true);
		}
		Ok(())
	}

	pub fn pen_up(&mut self) -> Result<()> {
		if self.pen_is_down != Some(false) {
			self.connection.send("SP,1,300")?;
			self.pen_is_down = Some(false);
		}
		Ok(())
	}
}

fn dist(a: (i32, i32), b: (i32, i32)) -> f64 {
	(((b.0 - a.0) as f64).powi(2) + ((b.1 - a.1) as f64).powi(2)).sqrt()
}
