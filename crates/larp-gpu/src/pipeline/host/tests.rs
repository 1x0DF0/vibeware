//! Root signature layout of host pipelines.

#[test]
fn amd_root_optimizations_stay_off_for_non_amd() {
    assert!(!super::constants_first(false));
    assert!(!super::deny_unused_stages(false));
}

#[test]
fn denied_stages_deny_absent_graphics_stages_and_keep_geometry() {
    use windows::Win32::Graphics::Direct3D12::*;

    let always_denied = D3D12_ROOT_SIGNATURE_FLAG_DENY_HULL_SHADER_ROOT_ACCESS
        | D3D12_ROOT_SIGNATURE_FLAG_DENY_DOMAIN_SHADER_ROOT_ACCESS
        | D3D12_ROOT_SIGNATURE_FLAG_DENY_AMPLIFICATION_SHADER_ROOT_ACCESS;

    let vs_ps = super::denied_stages(&[D3D12_SHADER_VISIBILITY_VERTEX, D3D12_SHADER_VISIBILITY_PIXEL]);
    assert_eq!(
        vs_ps,
        always_denied | D3D12_ROOT_SIGNATURE_FLAG_DENY_MESH_SHADER_ROOT_ACCESS
    );
    assert_eq!(vs_ps & D3D12_ROOT_SIGNATURE_FLAG_DENY_GEOMETRY_SHADER_ROOT_ACCESS, D3D12_ROOT_SIGNATURE_FLAG_NONE);

    let ms_ps = super::denied_stages(&[D3D12_SHADER_VISIBILITY_MESH, D3D12_SHADER_VISIBILITY_PIXEL]);
    assert_eq!(
        ms_ps,
        always_denied | D3D12_ROOT_SIGNATURE_FLAG_DENY_VERTEX_SHADER_ROOT_ACCESS
    );

    let vs_only = super::denied_stages(&[D3D12_SHADER_VISIBILITY_VERTEX]);
    assert_eq!(
        vs_only,
        always_denied
            | D3D12_ROOT_SIGNATURE_FLAG_DENY_MESH_SHADER_ROOT_ACCESS
            | D3D12_ROOT_SIGNATURE_FLAG_DENY_PIXEL_SHADER_ROOT_ACCESS
    );

    let ms_only = super::denied_stages(&[D3D12_SHADER_VISIBILITY_MESH]);
    assert_eq!(
        ms_only,
        always_denied
            | D3D12_ROOT_SIGNATURE_FLAG_DENY_VERTEX_SHADER_ROOT_ACCESS
            | D3D12_ROOT_SIGNATURE_FLAG_DENY_PIXEL_SHADER_ROOT_ACCESS
    );
}

#[test]
fn root_cost_counts_constants_tables_and_views_per_stage() {
    use windows::Win32::Graphics::Direct3D12::*;

    let range = D3D12_DESCRIPTOR_RANGE1 {
        RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_UAV,
        NumDescriptors: 1,
        BaseShaderRegister: 0,
        RegisterSpace: 0,
        Flags: D3D12_DESCRIPTOR_RANGE_FLAG_NONE,
        OffsetInDescriptorsFromTableStart: 0,
    };
    let params = [
        // 4 dwords for VS
        super::user_data_param(4, D3D12_SHADER_VISIBILITY_VERTEX),
        // 2 dwords (root SRV) for VS
        D3D12_ROOT_PARAMETER1 {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_SRV,
            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                Descriptor: D3D12_ROOT_DESCRIPTOR1 {
                    ShaderRegister: 0,
                    RegisterSpace: 0,
                    Flags: D3D12_ROOT_DESCRIPTOR_FLAG_NONE,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_VERTEX,
        },
        // 6 dwords for PS
        super::user_data_param(6, D3D12_SHADER_VISIBILITY_PIXEL),
        // 1 dword (descriptor table) for PS
        D3D12_ROOT_PARAMETER1 {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE1 {
                    NumDescriptorRanges: 1,
                    pDescriptorRanges: &range,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
        },
        // 2 dwords (root CBV) visible to ALL
        D3D12_ROOT_PARAMETER1 {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_CBV,
            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                Descriptor: D3D12_ROOT_DESCRIPTOR1 {
                    ShaderRegister: 1,
                    RegisterSpace: 0,
                    Flags: D3D12_ROOT_DESCRIPTOR_FLAG_NONE,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        },
    ];
    // Total = 4 + 2 + 6 + 1 + 2 = 15.
    // Max stage = ALL (2) + max(VS=6, PS=7) = 9.
    assert_eq!(super::root_cost(&params), (15, 9));
}

#[test]
fn user_data_param_targets_user_data_space_b0_with_stage_visibility() {
    use windows::Win32::Graphics::Direct3D12::*;

    let p = super::user_data_param(8, D3D12_SHADER_VISIBILITY_PIXEL);
    assert_eq!(p.ParameterType, D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS);
    assert_eq!(p.ShaderVisibility, D3D12_SHADER_VISIBILITY_PIXEL);
    // SAFETY: `ParameterType` is `32BIT_CONSTANTS`.
    let c = unsafe { p.Anonymous.Constants };
    assert_eq!(c.ShaderRegister, 0);
    assert_eq!(c.RegisterSpace, larp_shader::emit::USER_DATA_SPACE);
    assert_eq!(c.Num32BitValues, 8);
}

#[test]
fn hoisted_user_data_takes_the_first_root_indices_in_stage_order() {
    use windows::Win32::Graphics::Direct3D12::*;

    let mut params = Vec::new();
    let at = super::hoist_user_data(
        &mut params,
        &[(4, D3D12_SHADER_VISIBILITY_VERTEX), (0, D3D12_SHADER_VISIBILITY_PIXEL), (6, D3D12_SHADER_VISIBILITY_PIXEL)],
    );
    assert_eq!(at, [Some((0, 4)), None, Some((1, 6))]);
    assert_eq!(params.len(), 2);
    for (p, (dwords, visibility)) in params.iter().zip([(4, D3D12_SHADER_VISIBILITY_VERTEX), (6, D3D12_SHADER_VISIBILITY_PIXEL)]) {
        assert_eq!(p.ParameterType, D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS);
        assert_eq!(p.ShaderVisibility, visibility);
        // SAFETY: `ParameterType` is `32BIT_CONSTANTS`.
        assert_eq!(unsafe { p.Anonymous.Constants.Num32BitValues }, dwords);
    }
}
