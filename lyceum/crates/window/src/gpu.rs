//! The graphics device: one for the interface and for everything the program draws itself, so that
//! what it draws is shown in a panel without a copy.

use std::sync::Arc;

/// The graphics device and its queue. Cheap to clone; every clone is the same device.
#[derive(Clone, Debug)]
pub struct Gpu {
    /// The card, for what it can do.
    pub adapter: wgpu::Adapter,
    /// The device. A program that destroys it gets another before its next frame, as when it is
    /// lost ([`crate::App::device`]).
    pub device: wgpu::Device,
    /// Where its work is handed in.
    pub queue: wgpu::Queue,
}

/// What a program needs of the device for its own drawing. The window itself needs nothing out of
/// the ordinary.
#[derive(Clone, Debug, Default)]
pub struct Needs {
    /// Features it can't do without.
    pub features: wgpu::Features,
    /// Features it uses where there are any: it asks the device which it has.
    pub wishes: wgpu::Features,
    /// Limits it can't do without.
    pub limits: wgpu::Limits,
}

/// What a device calls when it is gone.
pub(crate) type OnLost = Arc<dyn Fn(String) + Send + Sync>;

impl Gpu {
    /// A device with no window, on a graphics card: never one that is imitated by the processor,
    /// which would be slow and would draw a little otherwise.
    ///
    /// # Errors
    /// When there is no graphics card, or none with what is needed.
    pub fn alone(needs: &Needs) -> Result<Gpu, String> {
        Self::first(needs, &nothing(), false, |backends| {
            Ok((instance(backends), None::<wgpu::Surface<'static>>))
        })
        .map(|(gpu, _)| gpu)
    }

    /// A device that takes every call and draws nothing, for counting what is sent to it where
    /// there is no graphics card.
    ///
    /// # Errors
    /// Never on a machine this is built for.
    pub fn imaginary() -> Result<Gpu, String> {
        let mut d = wgpu::InstanceDescriptor::new_without_display_handle();
        d.backends = wgpu::Backends::NOOP;
        d.backend_options.noop.enable = true;
        let adapter = pollster::block_on(
            wgpu::Instance::new(d).request_adapter(&wgpu::RequestAdapterOptions::default()),
        )
        .map_err(|e| e.to_string())?;
        Self::on(adapter, &Needs::default(), &nothing())
    }

    /// Whether it is such a one: what would be drawn beside it on a device of its own needn't be.
    #[must_use]
    pub fn is_imaginary(&self) -> bool {
        self.device.adapter_info().backend == wgpu::Backend::Noop
    }

    /// A device that can show itself in a window, and the surface it shows on.
    ///
    /// `surface` makes the window's surface for an instance of wgpu: each graphics system of the
    /// machine is tried in turn. One that is imitated by the processor is taken only when
    /// `imitated` ones will do.
    pub(crate) fn for_window(
        needs: &Needs,
        lost: &OnLost,
        imitated: bool,
        surface: impl Fn(&wgpu::Instance) -> Result<wgpu::Surface<'static>, String>,
    ) -> Result<(Gpu, wgpu::Surface<'static>), String> {
        let (gpu, surface) = Self::first(needs, lost, imitated, |backends| {
            let instance = instance(backends);
            let surface = surface(&instance)?;
            Ok((instance, Some(surface)))
        })?;
        // What is wrong with one picture must not take an evening's work with it.
        gpu.device.on_uncaptured_error(Arc::new(|e| {
            tracing::error!(%e, "the graphics device refused something");
        }));
        Ok((
            gpu,
            surface.ok_or("the graphics card can't draw to this window")?,
        ))
    }

    /// The first graphics system that has a card with what is needed.
    fn first(
        needs: &Needs,
        lost: &OnLost,
        imitated: bool,
        make: impl Fn(
            wgpu::Backends,
        ) -> Result<(wgpu::Instance, Option<wgpu::Surface<'static>>), String>,
    ) -> Result<(Gpu, Option<wgpu::Surface<'static>>), String> {
        let mut why = Vec::new();
        for backends in systems() {
            let (instance, surface) = match make(backends) {
                Ok(made) => made,
                Err(e) => {
                    why.push(e);
                    continue;
                }
            };
            let adapter =
                pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    compatible_surface: surface.as_ref(),
                    ..Default::default()
                }));
            let adapter = match adapter {
                Ok(a) => a,
                Err(e) => {
                    why.push(e.to_string());
                    continue;
                }
            };
            let info = adapter.get_info();
            if !imitated && info.device_type == wgpu::DeviceType::Cpu {
                why.push(format!("{} isn't a graphics card", info.name));
                continue;
            }
            match Self::on(adapter, needs, lost) {
                Ok(gpu) => {
                    tracing::info!(
                        card = info.name,
                        system = %info.backend,
                        driver = info.driver_info,
                        "drawing on"
                    );
                    return Ok((gpu, surface));
                }
                Err(e) => why.push(format!("{}: {e}", info.name)),
            }
        }
        tracing::error!("no graphics device: {}", why.join("; "));
        Err(
            "Lyceum needs a graphics card and found none it can use. Updating the graphics driver \
             may help."
                .to_owned(),
        )
    }

    fn on(adapter: wgpu::Adapter, needs: &Needs, lost: &OnLost) -> Result<Gpu, String> {
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("lyceum"),
            required_features: needs.features | (needs.wishes & adapter.features()),
            required_limits: needs.limits.clone(),
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;
        let lost = lost.clone();
        device.set_device_lost_callback(move |reason, message| {
            lost(match reason {
                wgpu::DeviceLostReason::Destroyed => "it was destroyed".to_owned(),
                wgpu::DeviceLostReason::Unknown => message,
            });
        });
        Ok(Gpu {
            adapter,
            device,
            queue,
        })
    }
}

/// The machine's graphics systems in the order they are tried: Direct3D first on Windows, whose
/// swap chain says when the display is ready for the next frame; that keeps the pointer close.
/// `WGPU_BACKEND` names others.
fn systems() -> Vec<wgpu::Backends> {
    if let Some(named) = wgpu::Backends::from_env() {
        return vec![named];
    }
    if cfg!(windows) {
        vec![
            wgpu::Backends::DX12,
            wgpu::Backends::VULKAN,
            wgpu::Backends::GL,
        ]
    } else {
        vec![wgpu::Backends::PRIMARY, wgpu::Backends::GL]
    }
}

/// An instance of wgpu for `backends`. Its shaders are optimized in every build, unless `WGPU_DEBUG`
/// says otherwise: left to itself, wgpu has Direct3D compile them without where debug assertions are
/// on, so what goes wrong only in a release's would never be seen before one.
fn instance(backends: wgpu::Backends) -> wgpu::Instance {
    let mut d = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    if std::env::var_os("WGPU_DEBUG").is_none() {
        d.flags.remove(wgpu::InstanceFlags::DEBUG);
    }
    d.backends = backends;
    let dx12 = &mut d.backend_options.dx12;
    dx12.shader_compiler = compiler(std::mem::take(&mut dx12.shader_compiler));
    wgpu::Instance::new(d)
}

/// What Direct3D 12 builds the shaders with: the compiler that is part of Windows, unless
/// `WGPU_DX12_COMPILER` names one. Left to itself, wgpu takes whichever other one is on the search
/// path, such as an SDK's, so what is drawn would depend on what else is installed.
fn compiler(asked: wgpu::Dx12Compiler) -> wgpu::Dx12Compiler {
    match asked {
        wgpu::Dx12Compiler::Auto => wgpu::Dx12Compiler::Fxc,
        named => named,
    }
}

fn nothing() -> OnLost {
    Arc::new(|_| {})
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (how the graphics device is opened)

    use super::*;

    #[test]
    fn a_compiler_found_on_the_search_path_is_never_taken_by_itself() {
        assert!(matches!(
            compiler(wgpu::Dx12Compiler::default()),
            wgpu::Dx12Compiler::Fxc
        ));
        assert!(matches!(
            compiler(wgpu::Dx12Compiler::default_dynamic_dxc()),
            wgpu::Dx12Compiler::DynamicDxc { .. }
        ));
    }
}
