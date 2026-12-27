//! From the moon to where the text was typed. The threads leave the strip in a wide turn, come to
//! the text from the left, as somebody writes, and run along its lines.

use super::{light::Knot, voice::soft};

const THREADS: usize = 13;
/// Seconds until the first one is there, and until the last one leaves.
const COMES: f32 = 0.38;
const LATER: f32 = 0.34;
/// How quick they are when they reach the text, points in a second.
const PACE: f32 = 1700.0;
/// Seconds they need to take on most of another colour.
const TURNS: f32 = 0.05;
const STEPS: usize = 72;

/// Counted from the top left of the picture.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Copy, Default)]
struct Spot {
    x: f32,
    y: f32,
}

/// A place of a thread: where, how much of it is seen, and how much it is in front.
#[derive(Clone, Copy)]
struct Bead {
    at: Spot,
    see: f32,
    front: f32,
}

pub struct Flight {
    t: f32,
    /// The lines of the text. The first begins where the cursor was.
    lines: Vec<Rect>,
    /// How far the screen goes to the right.
    wide: f32,
    /// The threads in front, what they turn into, and those behind.
    near: [f32; 3],
    turns: [f32; 3],
    far: [f32; 3],
    pub knots: Vec<Knot>,
    pub strips: Vec<(usize, usize)>,
}

fn sines(i: usize, each: f32, from: f32) -> f32 {
    (i as f32 * each + from).sin().abs()
}

impl Flight {
    pub fn new(lines: Vec<Rect>, wide: f32, near: [f32; 3], far: [f32; 3]) -> Self {
        Self { t: 0.0, lines, wide, near, turns: near, far, knots: vec![], strips: vec![] }
    }

    /// The threads in front get another colour: at once when they haven't been seen yet, otherwise on
    /// their way.
    pub fn turn(&mut self, near: [f32; 3]) {
        self.turns = near;
        if self.t == 0.0 {
            self.near = near;
        }
    }

    /// Whether there is still something to be seen. `a` is where the moon is.
    pub fn step(&mut self, dt: f32, (ax, ay): (f32, f32)) -> bool {
        self.t += dt;
        let k = 1.0 - (-dt / TURNS).exp();
        for (is, to) in self.near.iter_mut().zip(self.turns) {
            *is += (to - *is) * k;
        }
        self.knots.clear();
        self.strips.clear();
        let Some(first) = self.lines.first().copied() else { return false };
        let t = self.t;
        // Where the small letters are, not the middle of the line.
        let (bx, by) = (first.x, first.y + first.h / 2.0 + 1.5);
        // Out of the moon to the right, as they ran into it, and then to the text from the left.
        let up = if ay >= by { 1.0 } else { -1.0 };
        let (w, h) = ((ax - bx).abs(), (ay - by).abs());
        let p1 = Spot { x: (self.wide + 40.0).min(ax + 60.0 + (w * 0.28).min(150.0)), y: ay - up * h * 0.24 };
        let p2 = Spot { x: bx - (40.0 + w * 0.3).min(190.0).min(bx.max(0.0) * 1.5), y: by + up * h * 0.1 };
        let mut points = [(Spot::default(), 0f32); STEPS + 1];
        let mut long = 0.0;
        for i in 0..=STEPS {
            let s = i as f32 / STEPS as f32;
            let m = 1.0 - s;
            let [k0, k1, k2, k3] = [m * m * m, 3.0 * m * m * s, 3.0 * m * s * s, s * s * s];
            let p = Spot { x: k0 * ax + k1 * p1.x + k2 * p2.x + k3 * bx, y: k0 * ay + k1 * p1.y + k2 * p2.y + k3 * by };
            if i > 0 {
                let was = points[i - 1].0;
                long += (p.x - was.x).hypot(p.y - was.y);
            }
            points[i] = (p, long);
        }
        let long = long.max(1.0);
        // How far they are after some time: quicker and quicker, and on with the same pace where the
        // text is.
        let k = PACE * COMES / long;
        let gone = |own: f32| {
            let x = own / COMES;
            if x <= 0.0 {
                0.0
            } else if x >= 1.0 {
                long + (own - COMES) * PACE
            } else {
                long * ((x * x * x - 2.0 * x * x + x) * 0.45 + (3.0 - 2.0 * x) * x * x + (x * x * x - x * x) * k)
            }
        };
        // A place on the way, which way is up there, and how much of the way is behind it.
        let place = |d: f32| -> (Spot, Spot, f32) {
            if d >= long {
                return (Spot { x: bx + d - long, y: by }, Spot { x: 0.0, y: 1.0 }, 1.0);
            }
            let i = points.partition_point(|p| p.1 < d).clamp(1, STEPS);
            let ((p, from), (q, to)) = (points[i - 1], points[i]);
            let m = (d - from) / (to - from).max(1e-6);
            let (o, r) = (points[i.saturating_sub(2)].0, points[(i + 1).min(STEPS)].0);
            let (dx, dy) = ((q.x - o.x) * (1.0 - m) + (r.x - p.x) * m, (q.y - o.y) * (1.0 - m) + (r.y - p.y) * m);
            let n = dx.hypot(dy).max(1e-6);
            (Spot { x: p.x + (q.x - p.x) * m, y: p.y + (q.y - p.y) * m }, Spot { x: -dy / n, y: dx / n }, d / long)
        };
        let most = long + first.w;
        let mut beads: Vec<Bead> = Vec::with_capacity(200);
        for i in 0..THREADS * 2 {
            // As in the voice: one half of them is in front, the other behind.
            let back = i >= THREADS;
            let row = ((i % THREADS) as f32 + 0.5) / THREADS as f32 * 2.0 - 1.0;
            // Few of them run on through the text.
            let runs = !back && i % 3 == 0;
            let head = gone(t - 0.045 * sines(i, 2.3, 0.0)).min(if runs { most } else { long + 26.0 });
            let tail = gone(t - LATER - 0.05 * sines(i, 1.7, 1.0));
            if head <= 0.0 || tail >= head {
                continue;
            }
            beads.clear();
            let mut d = tail;
            loop {
                let (p, n, s) = place(d);
                // As wide as the moon, then a bundle that turns once, and as high as the letters in
                // the end.
                let (out, into) = (soft(s * 2.4), soft((s - 0.62) / 0.38));
                let wide = 15.0 * (1.0 - out) + 10.5 * out * (1.0 - into) + 6.4 * into;
                let still = soft(s * 5.0) * (1.0 - soft((s - 0.7) / 0.3));
                let turn = still * (2.1 * (s * 7.0 - t * 7.0).sin() + 0.6 * (s * 15.0 - t * 11.0).sin());
                let angle = if back { std::f32::consts::PI - row.asin() } else { row.asin() } + turn;
                let o = wide * angle.sin();
                let front = soft((angle.cos() + 1.0) / 2.0);
                // Brightest where it is new. In the text it goes out.
                let age = soft((d - tail) / ((head - tail) * 0.8).max(30.0));
                let ends = match (d > long, runs, back) {
                    (true, true, _) => 0.7 * (1.0 - soft((d - long) / first.w.max(1.0))),
                    (true, false, _) => 1.0 - (d - long) / 26.0,
                    (false, _, true) => 1.0 - soft((s - 0.75) / 0.2),
                    _ => 1.0,
                };
                let see = (0.1 + 0.72 * front) * (0.3 + 0.7 * age) * soft((d - 9.0) / 26.0) * ends;
                beads.push(Bead { at: Spot { x: p.x + n.x * o, y: p.y + n.y * o }, see, front });
                if d >= head {
                    break;
                }
                // Finer where it turns.
                d = (d + if !(0.34..=0.62).contains(&s) && s < 1.0 { 4.0 } else { 9.0 }).min(head);
            }
            self.ribbon(&beads);
        }
        // The lines below the first one
        let own = t - COMES;
        for n in 1..self.lines.len() {
            let l = self.lines[n];
            for i in 0..7 {
                let late = n as f32 * 0.07 + 0.04 * sines(i, 1.9, n as f32);
                let far = |t: f32| (t * PACE * 1.1).clamp(0.0, l.w);
                let (x1, x0) = (far(own - late), far(own - late - 0.14));
                if x1 <= 0.0 || x0 >= l.w || x1 - x0 < 1.0 {
                    continue;
                }
                let y = l.y + l.h / 2.0 + ((i as f32 + 0.5) / 7.0 - 0.5) * 13.0;
                let see = 0.55 * (1.0 - soft(x1 / l.w.max(260.0) - 0.1));
                let front = if i % 3 > 0 { 1.0 } else { 0.0 };
                self.ribbon(&[Bead { at: Spot { x: l.x + x0, y }, see: 0.0, front }, Bead { at: Spot { x: l.x + x1, y }, see, front }]);
            }
        }
        t < COMES + LATER + 0.05 + first.w / PACE + 0.1
    }

    /// Makes something out of a thread that has a width.
    fn ribbon(&mut self, beads: &[Bead]) {
        if beads.len() < 2 || beads.iter().all(|b| b.see < 0.01) {
            return;
        }
        let begun = self.knots.len();
        for (i, b) in beads.iter().enumerate() {
            let (p, q) = (beads[i.saturating_sub(1)].at, beads[(i + 1).min(beads.len() - 1)].at);
            let (dx, dy) = (q.x - p.x, q.y - p.y);
            let n = dx.hypot(dy).max(1e-6);
            let half = (0.6 + 0.5 * b.front) / 2.0;
            let k = soft((b.front - 0.3) / 0.24);
            let tone = |i: usize| (self.far[i] + (self.near[i] - self.far[i]) * k) * b.see;
            let colour = [tone(0), tone(1), tone(2), b.see];
            // Room for its soft edge.
            let far = half + 1.0;
            for side in [-far, far] {
                self.knots.push(Knot { at: [b.at.x - dy / n * side, b.at.y + dx / n * side], across: side, half, colour });
            }
        }
        self.strips.push((begun, self.knots.len() - begun));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_arrives_and_ends() {
        let lines = vec![Rect { x: 300.0, y: 200.0, w: 400.0, h: 18.0 }, Rect { x: 100.0, y: 222.0, w: 600.0, h: 18.0 }];
        let mut f = Flight::new(lines, 1440.0, [1.0; 3], [0.3, 0.5, 1.0]);
        let (mut steps, mut nearest) = (0, f32::INFINITY);
        while f.step(1.0 / 60.0, (720.0, 820.0)) {
            steps += 1;
            assert!(steps < 200, "it never ends");
            for k in &f.knots {
                assert!(k.at.iter().chain(&k.colour).all(|x| x.is_finite()) && (0.0..=1.001).contains(&k.colour[3]), "{k:?}");
                nearest = nearest.min((k.at[0] - 300.0).hypot(k.at[1] - 209.0));
            }
        }
        assert!(steps > 40 && nearest < 12.0, "{steps} {nearest}");
        assert!(!Flight::new(vec![], 1440.0, [1.0; 3], [1.0; 3]).step(0.01, (0.0, 0.0)));
    }

    #[test]
    fn it_turns_on_its_way() {
        let (white, blue) = ([1.0; 3], [0.1, 0.4, 0.8]);
        let mut f = Flight::new(vec![Rect { x: 300.0, y: 200.0, w: 400.0, h: 18.0 }], 1440.0, white, white);
        f.turn(blue);
        assert_eq!(f.near, blue, "nobody has seen it yet");
        f.step(1.0 / 60.0, (720.0, 820.0));
        f.turn(white);
        f.step(1.0 / 60.0, (720.0, 820.0));
        assert!(f.near[0] > 0.2 && f.near[0] < 0.6, "it jumps: {:?}", f.near);
        for _ in 0..15 {
            f.step(1.0 / 60.0, (720.0, 820.0));
        }
        assert!(f.near.iter().all(|c| *c > 0.98), "{:?}", f.near);
    }
}
