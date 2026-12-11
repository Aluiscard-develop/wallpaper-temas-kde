//! Cuadros por dmabuf: la imagen pintada se queda en la memoria de vídeo y Plasma la lee de ahí,
//! sin el viaje GPU → CPU → memoria compartida → GPU del camino por memoria compartida.
//!
//! Cada pantalla tiene un anillo de imágenes RGBA exportadas como dmabuf, con la disposición en
//! memoria (modificador) que prefiere la GPU. El hilo de pintado copia el
//! lienzo a la que `PipeWire` le deja libre; el otro hilo la entrega. wgpu no sabe exportar
//! memoria, así que la imagen se crea con Vulkan crudo y se envuelve como textura de wgpu.

// Vulkan crudo (ash) y la interfaz `hal` de wgpu: no hay otra forma de exportar un dmabuf.
#![allow(unsafe_code)]

use std::ffi::CStr;
use std::os::fd::{FromRawFd as _, OwnedFd};

use ash::vk;
use wgpu::hal::api::Vulkan;

use crate::gpu::{FORMATO, Gpu};

/// `DRM_FORMAT_MOD_LINEAR`.
pub const MODIFICADOR_LINEAL: u64 = 0;

/// Una imagen exportada: la textura de wgpu y el dmabuf con su disposición en memoria.
pub struct Imagen {
    pub textura: wgpu::Texture,
    pub fd: OwnedFd,
    /// Bytes por fila.
    pub stride: u32,
    pub offset: u32,
    /// Disposición en memoria (`DRM_FORMAT_MOD_…`).
    pub modificador: u64,
    /// Tamaño de la memoria exportada.
    pub tam: u32,
}

impl std::fmt::Debug for Imagen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Imagen")
            .field("fd", &self.fd)
            .field("stride", &self.stride)
            .field("offset", &self.offset)
            .field("tam", &self.tam)
            .finish_non_exhaustive()
    }
}

const DMA_BUF: vk::ExternalMemoryHandleTypeFlags = vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT;

fn tiene(extensiones: &[&CStr], nombre: &CStr) -> bool {
    extensiones.contains(&nombre)
}

/// Si la GPU puede exportar imágenes RGBA como dmabuf.
pub fn disponible(gpu: &Gpu) -> bool {
    // SAFETY: solo se consultan propiedades; el dispositivo de wgpu vive más que la consulta.
    let Some(hal) = (unsafe { gpu.dispositivo.as_hal::<Vulkan>() }) else {
        return false;
    };
    let ext = hal.enabled_device_extensions();
    if !tiene(ext, ash::khr::external_memory_fd::NAME)
        || !tiene(ext, ash::ext::external_memory_dma_buf::NAME)
    {
        return false;
    }
    let modificadores = tiene(ext, ash::ext::image_drm_format_modifier::NAME);
    !candidatos(&hal, modificadores).is_empty()
}

type Dispositivo = wgpu::hal::vulkan::Device;

/// Modificadores en los que la GPU sabe exportar una imagen RGBA: los suyos propios o, si no
/// tiene, el lineal. NVIDIA no deja a Plasma leer imágenes lineales, por eso van primero.
fn candidatos(hal: &Dispositivo, con_modificadores: bool) -> Vec<u64> {
    let instancia = hal.shared_instance().raw_instance();
    let fisico = hal.raw_physical_device();
    if !con_modificadores {
        return if exportable(hal, None) {
            vec![MODIFICADOR_LINEAL]
        } else {
            Vec::new()
        };
    }
    let mut lista = vk::DrmFormatModifierPropertiesListEXT::default();
    let mut props = vk::FormatProperties2::default().push_next(&mut lista);
    // SAFETY: estructuras válidas; la primera llamada solo cuenta.
    unsafe {
        instancia.get_physical_device_format_properties2(
            fisico,
            vk::Format::R8G8B8A8_UNORM,
            &mut props,
        );
    }
    let cuantos = lista.drm_format_modifier_count as usize;
    let mut datos = vec![vk::DrmFormatModifierPropertiesEXT::default(); cuantos];
    let mut lista = vk::DrmFormatModifierPropertiesListEXT::default()
        .drm_format_modifier_properties(&mut datos);
    let mut props = vk::FormatProperties2::default().push_next(&mut lista);
    // SAFETY: `datos` tiene sitio para los que contó la llamada anterior.
    unsafe {
        instancia.get_physical_device_format_properties2(
            fisico,
            vk::Format::R8G8B8A8_UNORM,
            &mut props,
        );
    }
    let validos: Vec<u64> = datos
        .iter()
        .filter(|d| {
            d.drm_format_modifier_plane_count == 1
                && d.drm_format_modifier_tiling_features
                    .contains(vk::FormatFeatureFlags::TRANSFER_DST)
        })
        .map(|d| d.drm_format_modifier)
        .filter(|&m| exportable(hal, Some(m)))
        .collect();
    let propios: Vec<u64> = validos
        .iter()
        .copied()
        .filter(|&m| m != MODIFICADOR_LINEAL)
        .collect();
    if propios.is_empty() { validos } else { propios }
}

/// Si una imagen RGBA con ese modificador (o lineal, sin él) se puede exportar como dmabuf.
fn exportable(hal: &Dispositivo, modificador: Option<u64>) -> bool {
    let mut externa = vk::PhysicalDeviceExternalImageFormatInfo::default().handle_type(DMA_BUF);
    let mut drm = vk::PhysicalDeviceImageDrmFormatModifierInfoEXT::default()
        .drm_format_modifier(modificador.unwrap_or(MODIFICADOR_LINEAL))
        .sharing_mode(vk::SharingMode::EXCLUSIVE);
    let mut info = vk::PhysicalDeviceImageFormatInfo2::default()
        .format(vk::Format::R8G8B8A8_UNORM)
        .ty(vk::ImageType::TYPE_2D)
        .usage(vk::ImageUsageFlags::TRANSFER_DST)
        .push_next(&mut externa);
    info = if modificador.is_some() {
        info.tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
            .push_next(&mut drm)
    } else {
        info.tiling(vk::ImageTiling::LINEAR)
    };
    let mut props_externas = vk::ExternalImageFormatProperties::default();
    let mut props = vk::ImageFormatProperties2::default().push_next(&mut props_externas);
    // SAFETY: estructuras válidas y encadenadas por ash.
    let ok = unsafe {
        hal.shared_instance()
            .raw_instance()
            .get_physical_device_image_format_properties2(
                hal.raw_physical_device(),
                &info,
                &mut props,
            )
    }
    .is_ok();
    ok && props_externas
        .external_memory_properties
        .external_memory_features
        .contains(vk::ExternalMemoryFeatureFlags::EXPORTABLE)
}

// Es una sola secuencia de llamadas a Vulkan: partirla más escondería el orden de limpieza.
#[allow(clippy::too_many_lines)]
/// Crea una imagen de `tam` exportable como dmabuf. Llamar solo si [`disponible`].
pub fn crear(gpu: &Gpu, tam: [u32; 2]) -> Result<Imagen, String> {
    // SAFETY: todo lo creado aquí es del mismo dispositivo; si algo falla se destruye antes de
    // salir, y al final la imagen y su memoria pasan a ser de wgpu (TextureMemory::Dedicated).
    unsafe {
        let hal = gpu
            .dispositivo
            .as_hal::<Vulkan>()
            .ok_or("el dispositivo no es Vulkan")?;
        let disp = hal.raw_device();
        let instancia = hal.shared_instance().raw_instance();
        let con_modificadores = tiene(
            hal.enabled_device_extensions(),
            ash::ext::image_drm_format_modifier::NAME,
        );
        let lista = candidatos(&hal, con_modificadores);
        let mut drm =
            vk::ImageDrmFormatModifierListCreateInfoEXT::default().drm_format_modifiers(&lista);
        let mut externa = vk::ExternalMemoryImageCreateInfo::default().handle_types(DMA_BUF);
        let mut creacion = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(vk::Format::R8G8B8A8_UNORM)
            .extent(vk::Extent3D {
                width: tam[0],
                height: tam[1],
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::LINEAR)
            .usage(vk::ImageUsageFlags::TRANSFER_DST)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .push_next(&mut externa);
        if con_modificadores {
            // El controlador elige de la lista el que más le conviene.
            creacion = creacion
                .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
                .push_next(&mut drm);
        }
        let imagen = disp
            .create_image(&creacion, None)
            .map_err(|e| format!("vkCreateImage: {e}"))?;
        let requisitos = disp.get_image_memory_requirements(imagen);
        let memoria = match reservar(&hal, imagen, &requisitos) {
            Ok(m) => m,
            Err(e) => {
                disp.destroy_image(imagen, None);
                return Err(e);
            }
        };
        let liberar = || {
            disp.destroy_image(imagen, None);
            disp.free_memory(memoria, None);
        };
        if let Err(e) = disp.bind_image_memory(imagen, memoria, 0) {
            liberar();
            return Err(format!("vkBindImageMemory: {e}"));
        }
        let fd_fn = ash::khr::external_memory_fd::Device::new(instancia, disp);
        let fd = match fd_fn.get_memory_fd(
            &vk::MemoryGetFdInfoKHR::default()
                .memory(memoria)
                .handle_type(DMA_BUF),
        ) {
            Ok(fd) => OwnedFd::from_raw_fd(fd),
            Err(e) => {
                liberar();
                return Err(format!("vkGetMemoryFdKHR: {e}"));
            }
        };
        let mut modificador = MODIFICADOR_LINEAL;
        if con_modificadores {
            let mut elegido = vk::ImageDrmFormatModifierPropertiesEXT::default();
            let drm_fn = ash::ext::image_drm_format_modifier::Device::new(instancia, disp);
            if let Err(e) = drm_fn.get_image_drm_format_modifier_properties(imagen, &mut elegido) {
                liberar();
                return Err(format!("vkGetImageDrmFormatModifierPropertiesEXT: {e}"));
            }
            modificador = elegido.drm_format_modifier;
        }
        let disposicion = disp.get_image_subresource_layout(
            imagen,
            vk::ImageSubresource {
                aspect_mask: if con_modificadores {
                    vk::ImageAspectFlags::MEMORY_PLANE_0_EXT
                } else {
                    vk::ImageAspectFlags::COLOR
                },
                mip_level: 0,
                array_layer: 0,
            },
        );
        let numero = |n: u64| u32::try_from(n).map_err(|_| "dmabuf demasiado grande".to_string());
        let (Ok(stride), Ok(offset), Ok(bytes)) = (
            numero(disposicion.row_pitch),
            numero(disposicion.offset),
            numero(requisitos.size),
        ) else {
            liberar();
            return Err("dmabuf demasiado grande".into());
        };
        drop(hal);
        Ok(Imagen {
            textura: envolver(gpu, imagen, memoria, tam),
            fd,
            stride,
            offset,
            modificador,
            tam: bytes,
        })
    }
}

/// Reserva memoria exportable como dmabuf para `imagen`.
///
/// # Safety
/// `imagen` es de ese dispositivo y `requisitos` son los suyos.
unsafe fn reservar(
    hal: &Dispositivo,
    imagen: vk::Image,
    requisitos: &vk::MemoryRequirements,
) -> Result<vk::DeviceMemory, String> {
    let instancia = hal.shared_instance().raw_instance();
    // SAFETY: lo garantiza quien llama.
    unsafe {
        let tipos = instancia.get_physical_device_memory_properties(hal.raw_physical_device());
        let tipo = elegir_memoria(&tipos, requisitos.memory_type_bits)
            .ok_or("no hay memoria que sirva para el dmabuf")?;
        let mut exportar = vk::ExportMemoryAllocateInfo::default().handle_types(DMA_BUF);
        let mut dedicada = vk::MemoryDedicatedAllocateInfo::default().image(imagen);
        let reserva = vk::MemoryAllocateInfo::default()
            .allocation_size(requisitos.size)
            .memory_type_index(tipo)
            .push_next(&mut exportar)
            .push_next(&mut dedicada);
        hal.raw_device()
            .allocate_memory(&reserva, None)
            .map_err(|e| format!("vkAllocateMemory: {e}"))
    }
}

/// Envuelve la imagen como textura de wgpu, que pasa a ser dueña de la imagen y su memoria.
///
/// # Safety
/// `imagen` y `memoria` son del dispositivo de `gpu`, la imagen es RGBA8 de `tam` con
/// `TRANSFER_DST` y está ligada a `memoria`.
unsafe fn envolver(
    gpu: &Gpu,
    imagen: vk::Image,
    memoria: vk::DeviceMemory,
    tam: [u32; 2],
) -> wgpu::Texture {
    // SAFETY: lo garantiza quien llama.
    unsafe {
        let hal = gpu
            .dispositivo
            .as_hal::<Vulkan>()
            .expect("ya se comprobó que el dispositivo es Vulkan");
        let tam3 = wgpu::Extent3d {
            width: tam[0],
            height: tam[1],
            depth_or_array_layers: 1,
        };
        let textura_hal = hal.texture_from_raw(
            imagen,
            &wgpu::hal::TextureDescriptor {
                label: Some("dmabuf"),
                size: tam3,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMATO,
                usage: wgpu::TextureUses::COPY_DST,
                memory_flags: wgpu::hal::MemoryFlags::empty(),
                texture_binding_view_dimension: None,
                view_formats: Vec::new(),
            },
            None,
            wgpu::hal::vulkan::TextureMemory::Dedicated(memoria),
        );
        drop(hal);
        gpu.dispositivo.create_texture_from_hal::<Vulkan>(
            textura_hal,
            &wgpu::TextureDescriptor {
                label: Some("dmabuf"),
                size: tam3,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMATO,
                usage: wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            wgpu::TextureUses::UNINITIALIZED,
            false,
        )
    }
}

/// Prefiere memoria local de la GPU; si no la hay entre las permitidas, cualquiera.
fn elegir_memoria(tipos: &vk::PhysicalDeviceMemoryProperties, permitidos: u32) -> Option<u32> {
    let validos = || (0..tipos.memory_type_count).filter(move |&i| permitidos & (1 << i) != 0);
    validos()
        .find(|&i| {
            tipos.memory_types[i as usize]
                .property_flags
                .contains(vk::MemoryPropertyFlags::DEVICE_LOCAL)
        })
        .or_else(|| validos().next())
}

/// Copia el lienzo pintado a la imagen y espera a que la GPU termine (el dmabuf se entrega
/// justo después, así que tiene que estar completo).
pub fn copiar(gpu: &Gpu, lienzo: &wgpu::Texture, imagen: &Imagen) {
    let mut cod = gpu
        .dispositivo
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("dmabuf"),
        });
    cod.copy_texture_to_texture(
        lienzo.as_image_copy(),
        imagen.textura.as_image_copy(),
        imagen.textura.size(),
    );
    let envio = gpu.cola.submit([cod.finish()]);
    let _ = gpu.dispositivo.poll(wgpu::PollType::Wait {
        submission_index: envio,
        timeout: None,
    });
}
