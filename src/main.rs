//! Winter Aurora - A Mesmerizing Terminal Winter Night Scene
//!
//! A Christmas gift: GPU shader-like effects rendered in pure Rust
//! Features: Aurora Borealis, Falling Snow, Twinkling Stars, Christmas Tree
//!
//! Run with: cargo run --release

use crossterm::{
    cursor::{Hide, Show},
    event::{poll, read, Event, KeyCode},
    execute,
    style::Color,
    terminal::{
        disable_raw_mode, enable_raw_mode, size, Clear, ClearType,
        EnterAlternateScreen, LeaveAlternateScreen,
    },
};
use noise::{NoiseFn, Perlin};
use rand::prelude::*;
use std::io::{stdout, BufWriter, Write};
use std::time::{Duration, Instant};

// ═══════════════════════════════════════════════════════════════════════════
// PARTICLE SYSTEMS
// ═══════════════════════════════════════════════════════════════════════════

#[derive(Clone)]
struct Snowflake {
    x: f64,
    y: f64,
    velocity_y: f64,
    velocity_x: f64,
    size: u8,
    drift_phase: f64,
    drift_speed: f64,
}

impl Snowflake {
    fn new(width: u16, _height: u16, rng: &mut ThreadRng) -> Self {
        Snowflake {
            x: rng.gen_range(0.0..width as f64),
            y: rng.gen_range(-10.0..0.0),
            velocity_y: rng.gen_range(0.3..1.2),
            velocity_x: 0.0,
            size: rng.gen_range(0..3),
            drift_phase: rng.gen_range(0.0..std::f64::consts::TAU),
            drift_speed: rng.gen_range(0.5..2.0),
        }
    }

    fn update(&mut self, dt: f64, time: f64, width: u16, height: u16, rng: &mut ThreadRng) {
        // Gentle sine-wave horizontal drift
        self.velocity_x = (time * self.drift_speed + self.drift_phase).sin() * 0.5;

        self.y += self.velocity_y * dt * 30.0;
        self.x += self.velocity_x * dt * 15.0;

        // Wrap around horizontally
        if self.x < 0.0 {
            self.x += width as f64;
        } else if self.x >= width as f64 {
            self.x -= width as f64;
        }

        // Reset if below screen
        if self.y >= height as f64 {
            *self = Snowflake::new(width, height, rng);
            self.y = -rng.gen_range(1.0..10.0);
        }
    }

    fn character(&self) -> char {
        match self.size {
            0 => '·',
            1 => '•',
            _ => '❄',
        }
    }
}

#[derive(Clone)]
struct Star {
    x: u16,
    y: u16,
    base_brightness: f64,
    twinkle_speed: f64,
    twinkle_phase: f64,
}

impl Star {
    fn new(width: u16, height: u16, rng: &mut ThreadRng) -> Self {
        Star {
            x: rng.gen_range(0..width),
            y: rng.gen_range(0..height / 3), // Stars only in upper third
            base_brightness: rng.gen_range(0.3..1.0),
            twinkle_speed: rng.gen_range(1.0..4.0),
            twinkle_phase: rng.gen_range(0.0..std::f64::consts::TAU),
        }
    }

    fn brightness(&self, time: f64) -> f64 {
        let twinkle = ((time * self.twinkle_speed + self.twinkle_phase).sin() + 1.0) / 2.0;
        (self.base_brightness * 0.5 + twinkle * 0.5).clamp(0.0, 1.0)
    }

    fn character(&self, time: f64) -> char {
        let b = self.brightness(time);
        if b > 0.8 {
            '✦'
        } else if b > 0.5 {
            '✧'
        } else if b > 0.3 {
            '·'
        } else {
            ' '
        }
    }
}

struct TreeLight {
    x: i16,
    y: i16,
    hue: f64,
    twinkle_speed: f64,
    twinkle_phase: f64,
}

impl TreeLight {
    fn brightness(&self, time: f64) -> f64 {
        let twinkle = ((time * self.twinkle_speed + self.twinkle_phase).sin() + 1.0) / 2.0;
        (0.3 + twinkle * 0.7).clamp(0.0, 1.0)
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// COLOR UTILITIES
// ═══════════════════════════════════════════════════════════════════════════

fn hsl_to_rgb(h: f64, s: f64, l: f64) -> (u8, u8, u8) {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;

    let (r, g, b) = match h as u32 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };

    (
        ((r + m) * 255.0) as u8,
        ((g + m) * 255.0) as u8,
        ((b + m) * 255.0) as u8,
    )
}

fn lerp_color(c1: (u8, u8, u8), c2: (u8, u8, u8), t: f64) -> (u8, u8, u8) {
    let t = t.clamp(0.0, 1.0);
    (
        (c1.0 as f64 + (c2.0 as f64 - c1.0 as f64) * t) as u8,
        (c1.1 as f64 + (c2.1 as f64 - c1.1 as f64) * t) as u8,
        (c1.2 as f64 + (c2.2 as f64 - c1.2 as f64) * t) as u8,
    )
}

// Aurora color palette - greens, cyans, magentas
fn aurora_color(t: f64, intensity: f64) -> (u8, u8, u8) {
    let colors = [
        (0, 255, 127),    // Spring green
        (0, 255, 200),    // Cyan-ish
        (100, 255, 218),  // Aquamarine
        (147, 112, 219),  // Medium purple
        (138, 43, 226),   // Blue violet
        (75, 0, 130),     // Indigo
        (0, 255, 127),    // Back to green
    ];

    let t = (t % 1.0) * (colors.len() - 1) as f64;
    let i = t as usize;
    let f = t - i as f64;

    let base = lerp_color(colors[i], colors[(i + 1) % colors.len()], f);

    // Apply intensity
    (
        (base.0 as f64 * intensity) as u8,
        (base.1 as f64 * intensity) as u8,
        (base.2 as f64 * intensity) as u8,
    )
}

// ═══════════════════════════════════════════════════════════════════════════
// AURORA BOREALIS RENDERER
// ═══════════════════════════════════════════════════════════════════════════

struct AuroraBorealis {
    perlin: Perlin,
    perlin2: Perlin,
}

impl AuroraBorealis {
    fn new() -> Self {
        let mut rng = rand::thread_rng();
        AuroraBorealis {
            perlin: Perlin::new(rng.gen()),
            perlin2: Perlin::new(rng.gen()),
        }
    }

    fn intensity_at(&self, x: f64, y: f64, time: f64, width: f64, height: f64) -> f64 {
        // Normalized coordinates
        let nx = x / width;
        let ny = y / height;

        // Aurora appears in the upper portion of the sky
        let vertical_falloff = if ny < 0.4 {
            1.0 - (ny / 0.4)
        } else {
            0.0
        };

        if vertical_falloff <= 0.0 {
            return 0.0;
        }

        // Multiple layers of noise for organic movement
        let scale1 = 2.0;
        let scale2 = 4.0;
        let scale3 = 8.0;

        let noise1 = self.perlin.get([nx * scale1 + time * 0.1, ny * scale1 * 0.3, time * 0.05]);
        let noise2 = self.perlin.get([nx * scale2 + time * 0.15, ny * scale2 * 0.5, time * 0.08]) * 0.5;
        let noise3 = self.perlin2.get([nx * scale3 + time * 0.2, ny * scale3, time * 0.1]) * 0.25;

        // Combine noises
        let combined = (noise1 + noise2 + noise3 + 1.0) / 2.0;

        // Curtain effect - vertical striping
        let curtain = ((nx * 15.0 + time * 0.3 + noise1 * 2.0).sin() + 1.0) / 2.0;

        // Wave motion
        let wave = (nx * 3.0 + time * 0.5).sin() * 0.1 + 0.9;

        (combined * curtain * wave * vertical_falloff).clamp(0.0, 1.0)
    }

    fn color_at(&self, x: f64, _y: f64, time: f64, width: f64) -> f64 {
        let nx = x / width;
        let color_noise = self.perlin2.get([nx * 3.0 + time * 0.1, time * 0.05, 0.0]);
        ((color_noise + 1.0) / 2.0 + time * 0.02) % 1.0
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// CHRISTMAS TREE
// ═══════════════════════════════════════════════════════════════════════════

struct ChristmasTree {
    base_x: i16,
    base_y: i16,
    lights: Vec<TreeLight>,
}

impl ChristmasTree {
    fn new(center_x: i16, bottom_y: i16) -> Self {
        let mut rng = rand::thread_rng();
        let mut lights = Vec::new();

        // Tree dimensions
        let height = 15;
        let max_width = 25;

        // Generate lights along the tree shape
        for row in 0..height {
            let _y = bottom_y - row - 1;
            let width_at_row = ((height - row) as f64 / height as f64 * max_width as f64) as i16;

            // Add lights randomly across this row
            let num_lights = (width_at_row / 4).max(1);
            for _ in 0..num_lights {
                let offset = rng.gen_range(-width_at_row/2..=width_at_row/2);
                // Check if this position is within the tree triangle
                if offset.abs() <= width_at_row / 2 {
                    lights.push(TreeLight {
                        x: offset,
                        y: -row - 1,
                        hue: rng.gen_range(0.0..360.0),
                        twinkle_speed: rng.gen_range(2.0..6.0),
                        twinkle_phase: rng.gen_range(0.0..std::f64::consts::TAU),
                    });
                }
            }
        }

        ChristmasTree {
            base_x: center_x,
            base_y: bottom_y,
            lights,
        }
    }

    fn render(&self, buffer: &mut Vec<Vec<(char, Option<Color>)>>, time: f64) {
        let height = 15i16;
        let max_width = 25i16;
        let width = buffer[0].len() as i16;
        let buf_height = buffer.len() as i16;

        // Draw tree shape
        for row in 0..height {
            let y = self.base_y - row - 1;
            if y < 0 || y >= buf_height {
                continue;
            }

            let width_at_row = ((height - row) as f64 / height as f64 * max_width as f64) as i16;

            for offset in -width_at_row/2..=width_at_row/2 {
                let x = self.base_x + offset;
                if x < 0 || x >= width {
                    continue;
                }

                // Tree foliage - darker green with some variation
                let green_var = 100 + ((offset + row) % 30) as u8;
                buffer[y as usize][x as usize] = ('▓', Some(Color::Rgb { r: 0, g: green_var, b: 20 }));
            }
        }

        // Draw trunk
        let trunk_width = 3;
        let trunk_height = 3;
        for row in 0..trunk_height {
            let y = self.base_y + row;
            if y < 0 || y >= buf_height {
                continue;
            }
            for offset in -trunk_width/2..=trunk_width/2 {
                let x = self.base_x + offset;
                if x >= 0 && x < width {
                    buffer[y as usize][x as usize] = ('█', Some(Color::Rgb { r: 101, g: 67, b: 33 }));
                }
            }
        }

        // Draw star on top
        let star_y = self.base_y - height - 1;
        if star_y >= 0 && star_y < buf_height && self.base_x >= 0 && self.base_x < width {
            let star_brightness = ((time * 3.0).sin() + 1.0) / 2.0;
            let yellow = (255.0 * (0.7 + star_brightness * 0.3)) as u8;
            buffer[star_y as usize][self.base_x as usize] = ('★', Some(Color::Rgb { r: yellow, g: yellow, b: 100 }));
        }

        // Draw lights
        for light in &self.lights {
            let x = self.base_x + light.x;
            let y = self.base_y + light.y;

            if x >= 0 && x < width && y >= 0 && y < buf_height {
                let brightness = light.brightness(time);
                let (r, g, b) = hsl_to_rgb(light.hue, 1.0, 0.3 + brightness * 0.4);

                if brightness > 0.5 {
                    buffer[y as usize][x as usize] = ('●', Some(Color::Rgb { r, g, b }));
                }
            }
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// GROUND / SNOW BANK
// ═══════════════════════════════════════════════════════════════════════════

fn render_ground(buffer: &mut Vec<Vec<(char, Option<Color>)>>, perlin: &Perlin, _time: f64) {
    let width = buffer[0].len();
    let height = buffer.len();

    // Snow-covered ground in bottom portion
    let ground_start = height - 5;

    for y in ground_start..height {
        let depth = y - ground_start;
        for x in 0..width {
            // Gentle rolling hills using noise
            let hill = perlin.get([x as f64 * 0.05, 0.0, 0.0]) * 2.0;
            let threshold = ground_start as f64 + hill;

            if y as f64 >= threshold {
                // Snow gradient - whiter on top, slightly blue-ish below
                let brightness = 255 - (depth * 15).min(50);
                let blue_tint = 255 - (depth * 5).min(20);
                buffer[y][x] = ('░', Some(Color::Rgb {
                    r: brightness as u8,
                    g: brightness as u8,
                    b: blue_tint as u8
                }));
            }
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// MAIN SCENE RENDERER
// ═══════════════════════════════════════════════════════════════════════════

struct WinterScene {
    aurora: AuroraBorealis,
    snowflakes: Vec<Snowflake>,
    stars: Vec<Star>,
    tree: ChristmasTree,
    ground_perlin: Perlin,
    width: u16,
    height: u16,
}

impl WinterScene {
    fn new(width: u16, height: u16) -> Self {
        let mut rng = rand::thread_rng();

        // Create snowflakes
        let num_snowflakes = ((width as u32 * height as u32) / 40) as usize;
        let snowflakes: Vec<Snowflake> = (0..num_snowflakes)
            .map(|_| {
                let mut sf = Snowflake::new(width, height, &mut rng);
                sf.y = rng.gen_range(0.0..height as f64); // Start distributed
                sf
            })
            .collect();

        // Create stars
        let num_stars = ((width as u32 * height as u32) / 100) as usize;
        let stars: Vec<Star> = (0..num_stars)
            .map(|_| Star::new(width, height, &mut rng))
            .collect();

        // Create tree in center-right
        let tree = ChristmasTree::new(
            (width as i16 * 3) / 4,
            (height as i16) - 5,
        );

        WinterScene {
            aurora: AuroraBorealis::new(),
            snowflakes,
            stars,
            tree,
            ground_perlin: Perlin::new(rng.gen()),
            width,
            height,
        }
    }

    fn update(&mut self, dt: f64, time: f64) {
        let mut rng = rand::thread_rng();
        for snowflake in &mut self.snowflakes {
            snowflake.update(dt, time, self.width, self.height, &mut rng);
        }
    }

    fn render(&self, time: f64) -> Vec<Vec<(char, Option<Color>)>> {
        let mut buffer: Vec<Vec<(char, Option<Color>)>> =
            vec![vec![(' ', None); self.width as usize]; self.height as usize];

        // Layer 1: Night sky gradient background
        for y in 0..self.height as usize {
            let t = y as f64 / self.height as f64;
            let darkness = (t * 30.0) as u8;
            let sky_color = Color::Rgb {
                r: darkness / 3,
                g: darkness / 2,
                b: 30 + darkness
            };
            for x in 0..self.width as usize {
                buffer[y][x] = (' ', Some(sky_color));
            }
        }

        // Layer 2: Stars
        for star in &self.stars {
            if star.x < self.width && star.y < self.height {
                let brightness = star.brightness(time);
                let b = (brightness * 255.0) as u8;
                buffer[star.y as usize][star.x as usize] = (
                    star.character(time),
                    Some(Color::Rgb { r: b, g: b, b: (b as f64 * 0.9) as u8 })
                );
            }
        }

        // Layer 3: Aurora Borealis
        for y in 0..(self.height as usize / 2) {
            for x in 0..self.width as usize {
                let intensity = self.aurora.intensity_at(
                    x as f64,
                    y as f64,
                    time,
                    self.width as f64,
                    self.height as f64
                );

                if intensity > 0.1 {
                    let color_t = self.aurora.color_at(x as f64, y as f64, time, self.width as f64);
                    let (r, g, b) = aurora_color(color_t, intensity);

                    // Choose character based on intensity
                    let ch = if intensity > 0.7 {
                        '█'
                    } else if intensity > 0.5 {
                        '▓'
                    } else if intensity > 0.3 {
                        '▒'
                    } else {
                        '░'
                    };

                    buffer[y][x] = (ch, Some(Color::Rgb { r, g, b }));
                }
            }
        }

        // Layer 4: Ground
        render_ground(&mut buffer, &self.ground_perlin, time);

        // Layer 5: Christmas Tree
        self.tree.render(&mut buffer, time);

        // Layer 6: Snowflakes (on top of everything)
        for snowflake in &self.snowflakes {
            let x = snowflake.x as usize;
            let y = snowflake.y as usize;
            if x < self.width as usize && y < self.height as usize {
                // White snowflakes with slight blue tint
                buffer[y][x] = (
                    snowflake.character(),
                    Some(Color::Rgb { r: 255, g: 255, b: 250 })
                );
            }
        }

        buffer
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// MAIN
// ═══════════════════════════════════════════════════════════════════════════

fn main() -> std::io::Result<()> {
    // Setup terminal
    enable_raw_mode()?;
    {
        let mut stdout = stdout();
        execute!(stdout, EnterAlternateScreen, Hide, Clear(ClearType::All))?;
    }

    let (width, height) = size()?;
    let mut scene = WinterScene::new(width, height);

    let start_time = Instant::now();
    let mut last_frame = Instant::now();
    let frame_duration = Duration::from_millis(50); // 20 FPS for smoother rendering

    // Title card
    let title = "✨ Winter Aurora ✨";
    let subtitle = "Press 'q' or Esc to exit • Merry Christmas!";
    let title_x = (width as usize).saturating_sub(title.chars().count()) / 2;
    let sub_x = (width as usize).saturating_sub(subtitle.chars().count()) / 2;

    loop {
        let frame_start = Instant::now();
        let dt = frame_start.duration_since(last_frame).as_secs_f64();
        let time = start_time.elapsed().as_secs_f64();
        last_frame = frame_start;

        // Update physics
        scene.update(dt, time);

        // Render scene and overlays
        {
            let stdout_handle = stdout();
            let mut writer = BufWriter::new(stdout_handle.lock());

            // Render main scene
            let buffer = scene.render(time);

            // Move cursor to top-left
            write!(writer, "\x1b[H")?;

            for (y, row) in buffer.iter().enumerate() {
                for (ch, color) in row.iter() {
                    if let Some(Color::Rgb { r, g, b }) = color {
                        write!(writer, "\x1b[38;2;{};{};{}m{}", r, g, b, ch)?;
                    } else {
                        write!(writer, "{}", ch)?;
                    }
                }
                if y < buffer.len() - 1 {
                    write!(writer, "\x1b[0m\r\n")?;
                }
            }

            // Draw title overlay
            write!(writer, "\x1b[{};{}H\x1b[38;2;255;223;128m{}", 1, title_x + 1, title)?;
            write!(writer, "\x1b[{};{}H\x1b[38;2;150;150;180m{}", height, sub_x + 1, subtitle)?;
            write!(writer, "\x1b[0m")?;

            writer.flush()?;
        }

        // Handle input with non-blocking poll
        let elapsed = frame_start.elapsed();
        let sleep_time = frame_duration.saturating_sub(elapsed);

        if poll(sleep_time)? {
            if let Event::Key(key_event) = read()? {
                match key_event.code {
                    KeyCode::Char('q') | KeyCode::Char('Q') | KeyCode::Esc => break,
                    KeyCode::Char('c') if key_event.modifiers.contains(crossterm::event::KeyModifiers::CONTROL) => break,
                    _ => {}
                }
            }
        }
    }

    // Cleanup
    {
        let mut stdout = stdout();
        execute!(stdout, Show, LeaveAlternateScreen)?;
    }
    disable_raw_mode()?;

    println!("\n🎄 Merry Christmas! Thank you for watching. 🎄\n");

    Ok(())
}
