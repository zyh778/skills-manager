use iced::Color;
use std::time::{Duration, Instant};

/// 三次缓出曲线（用于侧边栏、抽屉、弹窗遮罩、开关等界面过渡）
pub fn ease_out_cubic(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    1.0 - (1.0 - x).powi(3)
}

/// 标量线性插值
pub fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

/// RGBA 颜色线性插值
pub fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    let k = t.clamp(0.0, 1.0);
    Color {
        r: (a.r + (b.r - a.r) * k).clamp(0.0, 1.0),
        g: (a.g + (b.g - a.g) * k).clamp(0.0, 1.0),
        b: (a.b + (b.b - a.b) * k).clamp(0.0, 1.0),
        a: (a.a + (b.a - a.a) * k).clamp(0.0, 1.0),
    }
}

/// 周期相位（0.0..1.0），用于后台活动脉冲与不定长加载条
pub fn cyclic_phase(epoch: Instant, now: Instant, period: Duration) -> f32 {
    let p = period.as_secs_f32();
    if p <= f32::EPSILON {
        return 0.0;
    }
    let elapsed = now.saturating_duration_since(epoch).as_secs_f32();
    (elapsed % p) / p
}

/// 帧率无关的单值缓动状态机（静止时零开销，支持运动中途无缝重定向目标）
#[derive(Debug, Clone, Copy)]
pub struct AnimatedValue {
    from: f32,
    to: f32,
    started_at: Instant,
    duration: Duration,
}

impl AnimatedValue {
    pub fn new(initial: f32, now: Instant) -> Self {
        Self {
            from: initial,
            to: initial,
            started_at: now,
            duration: Duration::ZERO,
        }
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn value(&self, now: Instant) -> f32 {
        if self.duration.is_zero() || (self.to - self.from).abs() <= 0.0005 {
            return self.to;
        }
        let elapsed = now.saturating_duration_since(self.started_at);
        if elapsed >= self.duration {
            return self.to;
        }
        let raw_t = elapsed.as_secs_f32() / self.duration.as_secs_f32();
        lerp_f32(self.from, self.to, ease_out_cubic(raw_t))
    }

    pub fn is_animating(&self, now: Instant) -> bool {
        !self.duration.is_zero()
            && (self.to - self.from).abs() > 0.0005
            && now.saturating_duration_since(self.started_at) < self.duration
    }

    pub fn set_target(&mut self, target: f32, now: Instant, duration: Duration) {
        if (self.to - target).abs() <= 0.0005 {
            return;
        }
        let current = self.value(now);
        if duration.is_zero() || (current - target).abs() <= 0.0005 {
            self.set_immediate(target, now);
            return;
        }
        self.from = current;
        self.to = target;
        self.started_at = now;
        self.duration = duration;
    }

    pub fn set_immediate(&mut self, value: f32, now: Instant) {
        self.from = value;
        self.to = value;
        self.started_at = now;
        self.duration = Duration::ZERO;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animated_value_eases_smoothly_and_retargets_without_snapping() {
        let t0 = Instant::now();
        let mut anim = AnimatedValue::new(0.0, t0);
        assert!(!anim.is_animating(t0));
        assert!((anim.value(t0) - 0.0).abs() < 1e-5);

        anim.set_target(100.0, t0, Duration::from_millis(200));
        assert!(anim.is_animating(t0));

        let mid = t0 + Duration::from_millis(100);
        let mid_val = anim.value(mid);
        // ease_out_cubic(0.5) = 0.875
        assert!((mid_val - 87.5).abs() < 0.05, "mid_val={mid_val}");
        assert!(anim.is_animating(mid));

        // 中途反向重定向目标，不应发生跳变
        anim.set_target(0.0, mid, Duration::from_millis(200));
        assert!((anim.value(mid) - mid_val).abs() < 0.05);

        let end = mid + Duration::from_millis(210);
        assert!(!anim.is_animating(end));
        assert!((anim.value(end) - 0.0).abs() < 1e-5);
    }

    #[test]
    fn lerp_color_clamps_and_interpolates_all_channels() {
        let a = Color::from_rgba(0.0, 0.2, 0.4, 0.0);
        let b = Color::from_rgba(1.0, 0.6, 0.8, 1.0);
        let m = lerp_color(a, b, 0.5);
        assert!((m.r - 0.5).abs() < 1e-5);
        assert!((m.g - 0.4).abs() < 1e-5);
        assert!((m.b - 0.6).abs() < 1e-5);
        assert!((m.a - 0.5).abs() < 1e-5);
    }
}
