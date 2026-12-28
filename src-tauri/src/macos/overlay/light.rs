//! Draws the light with Metal: see light.metal for what it looks like, and voice.rs for how it
//! moves.

use std::collections::HashMap;

use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::{NSFont, NSFontWeightMedium};
use objc2_core_foundation::{CGFloat, CGSize};
use objc2_core_graphics::{kCGColorSpaceSRGB, CGColorSpace};
use objc2_foundation::NSString;
use objc2_metal::{
    MTLBlendFactor, MTLBlitCommandEncoder, MTLBuffer, MTLClearColor, MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue, MTLCopyAllDevices,
    MTLCreateSystemDefaultDevice, MTLDevice, MTLDrawable, MTLLibrary, MTLLoadAction, MTLOrigin, MTLPixelFormat, MTLPrimitiveType, MTLRegion,
    MTLRenderCommandEncoder, MTLRenderPassDescriptor, MTLRenderPipelineDescriptor, MTLRenderPipelineState, MTLResourceOptions, MTLSize,
    MTLStoreAction, MTLTexture, MTLTextureDescriptor, MTLTextureUsage,
};
use objc2_quartz_core::{CALayer, CAMetalDrawable, CAMetalLayer};

use super::{
    text,
    voice::{Column, Glyphs, Scene, Sheet, N, R},
};

type Device = ProtocolObject<dyn MTLDevice>;
type Pipeline = Retained<ProtocolObject<dyn MTLRenderPipelineState>>;
type Buffer = Retained<ProtocolObject<dyn MTLBuffer>>;

/// `Frame` in light.metal.
#[repr(C, align(16))]
#[derive(Clone, Copy, Default)]
struct Frame {
    size: [f32; 2],
    box_at: [f32; 2],
    half: [f32; 2],
    moon: [f32; 2],
    ink: [f32; 4],
    near: [f32; 4],
    far: [f32; 4],
    fade: [f32; 4],
    cell: [f32; 4],
    states: [f32; 4],
    shade: [f32; 4],
    aura: [f32; 4],
    stars: [f32; 4],
    arms: [f32; 16],
    lit: [f32; 16],
    bright: [f32; 16],
}

/// `Knot` in light.metal: a point of a thread, to one side of it.
#[repr(C, align(16))]
#[derive(Debug, Clone, Copy, Default)]
pub struct Knot {
    pub at: [f32; 2],
    pub across: f32,
    pub half: f32,
    pub colour: [f32; 4],
}

/// The letters of one line, and those of a long text.
struct Letters {
    font: Retained<NSFont>,
    /// How high their row in the sheet is, and where they stand in it.
    row: CGFloat,
    base: CGFloat,
    /// The words that are in the sheet.
    kept: HashMap<String, Glyphs>,
}

/// The sheet of letters: how large it is, and how much room there is around a word.
const SHEET: (usize, usize) = (2048, 1024);
const ROOM: CGFloat = 4.0;
const LEVELS: usize = 5;
/// No more is ever sent to the graphics card at once.
const COLUMNS: usize = 8192;
const KNOTS: usize = 32768;
/// While one picture is shown and another one waits, the next is made.
const TURNS: usize = 3;

pub struct Light {
    device: Retained<Device>,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    glass: Pipeline,
    moon: Pipeline,
    voice: Pipeline,
    thread: Pipeline,
    columns: Vec<Buffer>,
    knots: Vec<Buffer>,
    turn: usize,
    sheet: Retained<ProtocolObject<dyn MTLTexture>>,
    large: Letters,
    small: Letters,
    /// Where the next word comes, and how high the row is.
    pen: (usize, usize),
    row: usize,
    /// There are words in the sheet that are not in its smaller copies yet.
    fresh: bool,
    scale: CGFloat,
}

/// Something to draw on.
pub struct Canvas {
    pub layer: Retained<CALayer>,
    screen: Option<Retained<CAMetalLayer>>,
    size: CGSize,
    scale: CGFloat,
}

// SAFETY: it is made on one thread, so that nobody waits for it, and then used on the main thread
// only. What it holds may be used from any thread, as long as it is one at a time.
unsafe impl Send for Light {}

impl Light {
    /// `None` where there is no graphics card that can do it, as in some virtual machines.
    pub fn new() -> Option<Self> {
        // The one that needs the least power is good enough.
        let device = MTLCopyAllDevices().iter().find(|d| d.isLowPower() && !d.isHeadless()).or_else(|| MTLCreateSystemDefaultDevice())?;
        let made = Self::with(device);
        if let Err(e) = &made {
            log::error!("the strip can't be drawn: {e}");
        }
        made.ok()
    }

    fn with(device: Retained<Device>) -> Result<Self, String> {
        let source = NSString::from_str(include_str!("light.metal"));
        let library = device.newLibraryWithSource_options_error(&source, None).map_err(|e| e.to_string())?;
        let pipeline = |vertex: &str, fragment: &str, over: bool| -> Result<Pipeline, String> {
            let find = |name: &str| library.newFunctionWithName(&NSString::from_str(name)).ok_or_else(|| format!("no {name}"));
            let d = MTLRenderPipelineDescriptor::new();
            let (vertex, fragment) = (find(vertex)?, find(fragment)?);
            d.setVertexFunction(Some(&vertex));
            d.setFragmentFunction(Some(&fragment));
            // SAFETY: there is always a first one.
            let to = unsafe { d.colorAttachments().objectAtIndexedSubscript(0) };
            to.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
            to.setBlendingEnabled(true);
            let rest = if over { MTLBlendFactor::OneMinusSourceAlpha } else { MTLBlendFactor::One };
            to.setSourceRGBBlendFactor(MTLBlendFactor::One);
            to.setSourceAlphaBlendFactor(MTLBlendFactor::One);
            to.setDestinationRGBBlendFactor(rest);
            to.setDestinationAlphaBlendFactor(rest);
            device.newRenderPipelineStateWithDescriptor_error(&d).map_err(|e| e.to_string())
        };
        let buffers = |bytes: usize| -> Result<Vec<Buffer>, String> {
            (0..TURNS).map(|_| device.newBufferWithLength_options(bytes, MTLResourceOptions::StorageModeShared).ok_or_else(|| "no room".to_string())).collect()
        };
        let d = MTLTextureDescriptor::new();
        d.setPixelFormat(MTLPixelFormat::R8Unorm);
        d.setUsage(MTLTextureUsage::ShaderRead);
        // SAFETY: a size every graphics card can do.
        unsafe {
            d.setWidth(SHEET.0);
            d.setHeight(SHEET.1);
            d.setMipmapLevelCount(LEVELS);
        }
        let sheet = device.newTextureWithDescriptor(&d).ok_or("no room for letters")?;
        // SAFETY: an AppKit constant.
        let font = |size| NSFont::systemFontOfSize_weight(size, unsafe { NSFontWeightMedium });
        Ok(Self {
            glass: pipeline("full_v", "glass_f", true)?,
            moon: pipeline("full_v", "moon_f", false)?,
            voice: pipeline("voice_v", "voice_f", false)?,
            thread: pipeline("thread_v", "thread_f", true)?,
            columns: buffers(COLUMNS * size_of::<Column>())?,
            knots: vec![],
            turn: 0,
            sheet,
            large: Letters { font: font(17.0), row: 32.0, base: 16.0 - 5.9, kept: HashMap::new() },
            small: Letters { font: font(14.0), row: 24.0, base: 12.0 - 4.9, kept: HashMap::new() },
            pen: (0, 0),
            row: 0,
            fresh: false,
            scale: 2.0,
            queue: device.newCommandQueue().ok_or("no queue")?,
            device,
        })
    }

    pub fn canvas(&self) -> Canvas {
        let layer = CAMetalLayer::new();
        layer.setDevice(Some(&self.device));
        layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        layer.setOpaque(false);
        layer.setFramebufferOnly(true);
        layer.setMaximumDrawableCount(TURNS);
        // SAFETY: a constant of the system's.
        layer.setColorspace(CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB })).as_deref());
        Canvas { layer: Retained::into_super(layer.clone()), screen: Some(layer), size: CGSize::ZERO, scale: 1.0 }
    }

    /// A picture nobody sees on the screen.
    #[cfg(debug_assertions)]
    pub fn picture(&self) -> Canvas {
        Canvas { layer: CALayer::layer(), screen: None, size: CGSize::ZERO, scale: 1.0 }
    }

    /// How many pixels a point has where all this is seen.
    pub fn set_scale(&mut self, scale: CGFloat) {
        if self.scale != scale {
            self.scale = scale;
            self.forget();
        }
    }

    fn forget(&mut self) {
        self.large.kept.clear();
        self.small.kept.clear();
        (self.pen, self.row) = ((0, 0), 0);
    }

    /// Makes room for new words, when there is little left.
    pub fn tidy(&mut self) {
        if self.pen.1 > SHEET.1 / 2 {
            self.forget();
        }
    }

    fn letters(&mut self, small: bool) -> &mut Letters {
        if small {
            &mut self.small
        } else {
            &mut self.large
        }
    }

    /// Draws a word into the sheet.
    fn draws(&mut self, text: &str, small: bool) -> Glyphs {
        let scale = self.scale;
        let with = self.letters(small);
        let Some(word) = text::grey(text, &with.font, ROOM, with.row, with.base, scale) else { return Glyphs::default() };
        let (across, down) = (word.across.min(SHEET.0), word.down);
        // All in one row are as high.
        if self.pen.0 + across > SHEET.0 || (self.pen.0 > 0 && self.row != down) {
            self.pen = (0, self.pen.1 + self.row);
        }
        if self.pen.1 + down > SHEET.1 {
            self.forget();
        }
        self.row = down;
        let (x, y) = self.pen;
        let region = MTLRegion { origin: MTLOrigin { x, y, z: 0 }, size: MTLSize { width: across, height: down, depth: 1 } };
        // SAFETY: that many pixels are there, and the region is inside of the sheet.
        unsafe {
            let from = std::ptr::NonNull::new_unchecked(word.pixels.as_ptr().cast_mut().cast());
            self.sheet.replaceRegion_mipmapLevel_withBytes_bytesPerRow(region, 0, from, word.across);
        }
        self.fresh = true;
        self.pen.0 += across;
        let (room, wide) = (ROOM * self.scale, word.wide.min((across as CGFloat) / self.scale - ROOM));
        let g = Glyphs {
            u0: ((x as CGFloat + room) / SHEET.0 as CGFloat) as f32,
            u1: ((x as CGFloat + room + wide * self.scale) / SHEET.0 as CGFloat) as f32,
            v: ((y as CGFloat + down as CGFloat / 2.0) / SHEET.1 as CGFloat) as f32,
            w: wide as f32,
        };
        self.letters(small).kept.insert(text.into(), g);
        g
    }

    /// Draws the strip. `at` is where its middle is, from the middle of the picture, y down.
    pub fn strip(&mut self, canvas: &Canvas, s: &Scene, at: [f32; 2], bright_day: bool) {
        let size = [canvas.size.width as f32, canvas.size.height as f32];
        let row = if s.small { self.small.row } else { self.large.row };
        let mut f = Frame {
            size,
            box_at: at,
            half: [s.w / 2.0, s.h / 2.0],
            // A star makes some room for the small ones beside it, and is a little larger, as there is
            // less of it.
            moon: [at[0] + s.moon.0 - 2.5 * s.star, at[1] + s.moon.1 + 1.2 * s.star],
            ink: [s.ink[0], s.ink[1], s.ink[2], R * (1.0 + 0.08 * s.star + 0.1 * s.star * s.loud)],
            near: [s.near[0], s.near[1], s.near[2], s.t],
            far: [s.far[0], s.far[1], s.far[2], s.flow],
            fade: [s.fade[0], s.fade[1], s.fade[2], s.deep],
            cell: [((row * self.scale) / SHEET.1 as CGFloat) as f32, row as f32, s.reach, 0.5 / self.scale as f32 + 0.05],
            states: [s.loud, s.dark, s.tick, s.broken],
            shade: {
                let [far, close] = if bright_day { [0.3, 0.22] } else { [0.42, 0.3] };
                [far, close, s.apart, if s.small { 6.1 } else { 7.4 }]
            },
            aura: [s.aura[0], s.aura[1], s.aura[2], s.slim],
            stars: [s.sparks[0], s.sparks[1], s.side, 0.0],
            ..Default::default()
        };
        f.arms[..N].copy_from_slice(&s.arms);
        f.lit[..N].copy_from_slice(&s.lit);
        f.bright[..N].copy_from_slice(&s.bright);
        let turn = self.next();
        let n = s.columns.len().min(COLUMNS);
        let columns = &self.columns[turn];
        // SAFETY: the buffer has room for that many, and nobody else uses it right now.
        unsafe { std::ptr::copy_nonoverlapping(s.columns.as_ptr(), columns.contents().as_ptr().cast::<Column>(), n) };
        let fresh = std::mem::take(&mut self.fresh);
        self.draw(canvas, |commands| {
            if fresh {
                if let Some(copies) = commands.blitCommandEncoder() {
                    copies.generateMipmapsForTexture(&self.sheet);
                    copies.endEncoding();
                }
            }
        }, |pen| {
            // SAFETY: everything that is given to the shaders is what they expect.
            unsafe {
                bytes(pen, &f, 0);
                pen.setVertexBuffer_offset_atIndex(Some(columns), 0, 1);
                pen.setFragmentTexture_atIndex(Some(&self.sheet), 0);
                let part = |[x0, y0, x1, y1]: [f32; 4]| {
                    let part = [x0, y0, x1, y1];
                    pen.setVertexBytes_length_atIndex(std::ptr::NonNull::from(&part).cast(), size_of_val(&part), 1);
                    pen.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::TriangleStrip, 0, 4);
                };
                pen.setRenderPipelineState(&self.glass);
                part([-size[0] / 2.0, -size[1] / 2.0, size[0] / 2.0, size[1] / 2.0]);
                pen.setRenderPipelineState(&self.moon);
                let far = R + 44.0;
                part([f.moon[0] - far, f.moon[1] - far, f.moon[0] + far, f.moon[1] + far]);
                pen.setRenderPipelineState(&self.voice);
                pen.setVertexBuffer_offset_atIndex(Some(columns), 0, 1);
                for (from, long) in s.strips.iter().filter(|(from, long)| from + long <= n) {
                    pen.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::TriangleStrip, from * 2, long * 2);
                }
            }
        });
    }

    /// Draws threads. Each of `strips` is one: where it begins in `knots`, and how many there are.
    pub fn threads(&mut self, canvas: &Canvas, knots: &[Knot], strips: &[(usize, usize)]) {
        if self.knots.is_empty() {
            let make = || self.device.newBufferWithLength_options(KNOTS * size_of::<Knot>(), MTLResourceOptions::StorageModeShared);
            self.knots = (0..TURNS).filter_map(|_| make()).collect();
        }
        let turn = self.next();
        let Some(buffer) = self.knots.get(turn) else { return };
        let n = knots.len().min(KNOTS);
        // SAFETY: the buffer has room for that many, and nobody else uses it right now.
        unsafe { std::ptr::copy_nonoverlapping(knots.as_ptr(), buffer.contents().as_ptr().cast::<Knot>(), n) };
        let size = [canvas.size.width as f32, canvas.size.height as f32];
        let px = [0.5 / self.scale as f32 + 0.05, 0.0];
        self.draw(canvas, |_| {}, |pen| {
            // SAFETY: as above.
            unsafe {
                pen.setRenderPipelineState(&self.thread);
                pen.setVertexBytes_length_atIndex(std::ptr::NonNull::from(&size).cast(), size_of_val(&size), 0);
                pen.setFragmentBytes_length_atIndex(std::ptr::NonNull::from(&px).cast(), size_of_val(&px), 0);
                pen.setVertexBuffer_offset_atIndex(Some(buffer), 0, 1);
                for (from, long) in strips.iter().filter(|(from, long)| from + long <= n) {
                    pen.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::TriangleStrip, *from, *long);
                }
            }
        });
    }

    fn next(&mut self) -> usize {
        self.turn = (self.turn + 1) % TURNS;
        self.turn
    }

    fn draw(
        &self,
        canvas: &Canvas,
        first: impl FnOnce(&ProtocolObject<dyn MTLCommandBuffer>),
        with: impl FnOnce(&ProtocolObject<dyn MTLRenderCommandEncoder>),
    ) {
        let Some(commands) = self.queue.commandBuffer() else { return };
        first(&commands);
        let drawable = match &canvas.screen {
            Some(screen) => screen.nextDrawable(),
            None => None,
        };
        #[cfg(debug_assertions)]
        let picture = if canvas.screen.is_none() { self.blank(canvas) } else { None };
        #[cfg(not(debug_assertions))]
        let picture: Option<Retained<ProtocolObject<dyn MTLTexture>>> = None;
        let Some(texture) = drawable.as_ref().map(|d| d.texture()).or_else(|| picture.clone()) else { return commands.commit() };
        let pass = MTLRenderPassDescriptor::new();
        // SAFETY: there is always a first one.
        let to = unsafe { pass.colorAttachments().objectAtIndexedSubscript(0) };
        to.setTexture(Some(&texture));
        to.setLoadAction(MTLLoadAction::Clear);
        to.setClearColor(MTLClearColor { red: 0.0, green: 0.0, blue: 0.0, alpha: 0.0 });
        to.setStoreAction(MTLStoreAction::Store);
        let Some(pen) = commands.renderCommandEncoderWithDescriptor(&pass) else { return commands.commit() };
        with(&pen);
        pen.endEncoding();
        if let Some(drawable) = &drawable {
            let drawable: &ProtocolObject<dyn MTLDrawable> = ProtocolObject::from_ref(&**drawable);
            commands.presentDrawable(drawable);
        }
        commands.commit();
        #[cfg(debug_assertions)]
        if let Some(picture) = picture {
            commands.waitUntilCompleted();
            canvas.keep(&picture);
        }
    }

    #[cfg(debug_assertions)]
    fn blank(&self, canvas: &Canvas) -> Option<Retained<ProtocolObject<dyn MTLTexture>>> {
        let (w, h) = canvas.pixels();
        let d = MTLTextureDescriptor::new();
        d.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        d.setUsage(MTLTextureUsage::RenderTarget);
        // SAFETY: a size every graphics card can do.
        unsafe {
            d.setWidth(w);
            d.setHeight(h);
        }
        self.device.newTextureWithDescriptor(&d)
    }
}

impl Sheet for Light {
    fn wide(&mut self, text: &str, small: bool) -> f32 {
        let with = self.letters(small);
        let known = with.kept.get(text).map(|g| g.w);
        known.unwrap_or_else(|| text::wide(text, &with.font) as f32)
    }

    /// A word, drawn once and kept.
    fn word(&mut self, text: &str, small: bool) -> Glyphs {
        let known = self.letters(small).kept.get(text).copied();
        known.unwrap_or_else(|| self.draws(text, small))
    }
}

/// Gives the same to both shaders.
unsafe fn bytes<T>(pen: &ProtocolObject<dyn MTLRenderCommandEncoder>, all: &T, at: usize) {
    let from = std::ptr::NonNull::from(all).cast();
    pen.setVertexBytes_length_atIndex(from, size_of::<T>(), at);
    pen.setFragmentBytes_length_atIndex(from, size_of::<T>(), at);
}

impl Canvas {
    /// Makes it that large, with that many pixels in a point.
    pub fn fit(&mut self, size: CGSize, scale: CGFloat) {
        (self.size, self.scale) = (size, scale);
        self.layer.setContentsScale(scale);
        if let Some(screen) = &self.screen {
            let (w, h) = self.pixels();
            screen.setDrawableSize(CGSize::new(w as CGFloat, h as CGFloat));
        }
    }

    fn pixels(&self) -> (usize, usize) {
        ((self.size.width * self.scale).round() as usize, (self.size.height * self.scale).round() as usize)
    }

    /// Shows what was drawn, without a screen.
    #[cfg(debug_assertions)]
    fn keep(&self, picture: &ProtocolObject<dyn MTLTexture>) {
        use objc2_core_graphics::{CGBitmapContextCreate, CGBitmapContextCreateImage, CGImageAlphaInfo, CGImageByteOrderInfo};

        let (w, h) = self.pixels();
        let mut all = vec![0u8; w * h * 4];
        let region = MTLRegion { origin: MTLOrigin { x: 0, y: 0, z: 0 }, size: MTLSize { width: w, height: h, depth: 1 } };
        // SAFETY: there is room for all of it, and the picture made of it is a copy.
        unsafe {
            picture.getBytes_bytesPerRow_fromRegion_mipmapLevel(std::ptr::NonNull::new_unchecked(all.as_mut_ptr().cast()), w * 4, region, 0);
            let space = CGColorSpace::with_name(Some(kCGColorSpaceSRGB));
            let how = CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0;
            let context = CGBitmapContextCreate(all.as_mut_ptr().cast(), w, h, 8, w * 4, space.as_deref(), how);
            if let Some(image) = CGBitmapContextCreateImage(context.as_deref()) {
                self.layer.setContents(Some(image.as_ref()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_sides_mean_the_same() {
        // Eight numbers, then nine groups of four and three of sixteen: as Metal lays it out.
        assert_eq!(size_of::<Frame>(), 32 + 9 * 16 + 3 * 64);
        assert_eq!((size_of::<Column>(), size_of::<Knot>()), (40, 32));
    }

    #[test]
    fn it_can_be_drawn() {
        let Some(mut light) = Light::new() else { return eprintln!("no graphics card here") };
        let (a, b) = (light.word("Hello,", false), light.word("Hello, everybody", false));
        assert!(a.w > 30.0 && b.w > a.w * 2.0 && b.u0 > a.u1, "{a:?} {b:?}");
        assert_eq!(light.word("Hello,", false), a);
        let c = light.word("Hello,", true);
        assert!(c.w < a.w && c.v > a.v, "{a:?} {c:?}");
        for i in 0..2000 {
            let g = light.word(&format!("number {i}"), i % 7 > 2);
            assert!(g.u1 <= 1.0 && g.v <= 1.0, "{g:?}");
        }
    }
}
