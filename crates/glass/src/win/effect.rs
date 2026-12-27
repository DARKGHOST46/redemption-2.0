//! Minimal WinRT/Direct2D composition effect nodes for saturation-boosted backdrop glass.

use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Graphics::Effects::{
    IGraphicsEffect, IGraphicsEffect_Impl, IGraphicsEffectSource, IGraphicsEffectSource_Impl,
};
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Graphics::Direct2D::{CLSID_D2D1GaussianBlur, CLSID_D2D1Saturation};
use windows::Win32::System::WinRT::Graphics::Direct2D::{
    GRAPHICS_EFFECT_PROPERTY_MAPPING, IGraphicsEffectD2D1Interop, IGraphicsEffectD2D1Interop_Impl,
};
use windows_core::{GUID, HSTRING, Interface, PCWSTR, Result as WinResult, implement};

pub enum EffectProp {
    F32(f32),
    U32(u32),
}

#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
pub struct BackdropEffect {
    effect_id: GUID,
    props: Vec<EffectProp>,
    source: IGraphicsEffectSource,
}

impl BackdropEffect {
    pub fn saturation(source: IGraphicsEffectSource, amount: f32) -> IGraphicsEffect {
        Self {
            effect_id: CLSID_D2D1Saturation,
            props: vec![EffectProp::F32(amount)],
            source,
        }
        .into()
    }

    pub fn gaussian_blur(source: IGraphicsEffectSource, sigma: f32) -> IGraphicsEffect {
        Self {
            effect_id: CLSID_D2D1GaussianBlur,
            props: vec![EffectProp::F32(sigma), EffectProp::U32(1), EffectProp::U32(1)],
            source,
        }
        .into()
    }
}

impl IGraphicsEffect_Impl for BackdropEffect_Impl {
    fn Name(&self) -> WinResult<HSTRING> {
        Ok(HSTRING::new())
    }

    fn SetName(&self, _name: &HSTRING) -> WinResult<()> {
        Ok(())
    }
}

impl IGraphicsEffectSource_Impl for BackdropEffect_Impl {}

impl IGraphicsEffectD2D1Interop_Impl for BackdropEffect_Impl {
    fn GetEffectId(&self) -> WinResult<GUID> {
        Ok(self.effect_id)
    }

    fn GetNamedPropertyMapping(
        &self,
        _name: &PCWSTR,
        _index: *mut u32,
        _mapping: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING,
    ) -> WinResult<()> {
        Err(E_INVALIDARG.into())
    }

    fn GetPropertyCount(&self) -> WinResult<u32> {
        Ok(self.props.len() as u32)
    }

    fn GetProperty(&self, index: u32) -> WinResult<IPropertyValue> {
        match self.props.get(index as usize) {
            Some(EffectProp::F32(v)) => PropertyValue::CreateSingle(*v)?.cast(),
            Some(EffectProp::U32(v)) => PropertyValue::CreateUInt32(*v)?.cast(),
            None => Err(E_INVALIDARG.into()),
        }
    }

    fn GetSource(&self, _index: u32) -> WinResult<IGraphicsEffectSource> {
        Ok(self.source.clone())
    }

    fn GetSourceCount(&self) -> WinResult<u32> {
        Ok(1)
    }
}
