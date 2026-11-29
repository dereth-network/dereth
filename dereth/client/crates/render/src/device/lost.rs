//! A lost graphics device, in words: which answers from the device mean it is gone, and what the
//! device and the driver said about why, as one line for the log and the crash report.
//!
//! The backends call these with the raw codes they were answered with, so the words are the same
//! whichever backend lost its device, and the mapping is tested without one.

use crate::RenderError;

/// The four answers from Direct3D 12 and DXGI that mean the device is gone, by name: removed,
/// stopped responding (hung), reset, or the driver failed inside itself.
#[must_use]
pub fn dxgi_loss_name(code: i32) -> Option<&'static str> {
    // HRESULTs are written as their unsigned hex, so they are compared as one.
    match code as u32 {
        0x887A_0005 => Some("DXGI_ERROR_DEVICE_REMOVED"),
        0x887A_0006 => Some("DXGI_ERROR_DEVICE_HUNG"),
        0x887A_0007 => Some("DXGI_ERROR_DEVICE_RESET"),
        0x887A_0020 => Some("DXGI_ERROR_DRIVER_INTERNAL_ERROR"),
        _ => None,
    }
}

/// What the device said when asked why it was removed, by name where it is one of the answers it
/// gives, and as eight hex digits otherwise.
#[must_use]
pub fn removal_reason_name(code: i32) -> String {
    if let Some(name) = dxgi_loss_name(code) {
        return name.to_owned();
    }
    match code as u32 {
        0 => "none given".to_owned(),
        0x887A_0001 => "DXGI_ERROR_INVALID_CALL".to_owned(),
        0x8007_000E => "E_OUTOFMEMORY".to_owned(),
        other => format!("{other:#010X}"),
    }
}

/// The error for a call `what` that the device answered with `code`: a lost device when `code`
/// is one of [`dxgi_loss_name`]'s, and otherwise `None`.
#[must_use]
pub fn dxgi_lost(what: &str, code: i32) -> Option<RenderError> {
    dxgi_loss_name(code).map(|name| RenderError::DeviceLost {
        reason: format!("{what}: {name}"),
    })
}

/// `reason` with what the device said when asked why it was removed (`removed`, the answer's
/// code) and what its record of the last commands says (`record`, empty when it kept none).
#[must_use]
pub fn with_removal_reason(reason: &str, removed: i32, record: &str) -> String {
    let mut out = format!("{reason}; removal reason {}", removal_reason_name(removed));
    if !record.is_empty() {
        out.push_str("; ");
        out.push_str(record);
    }
    out
}

/// The names of the operations Direct3D 12's command record lists, by their number.
const BREADCRUMB_OPS: [&str; 46] = [
    "SetMarker",
    "BeginEvent",
    "EndEvent",
    "DrawInstanced",
    "DrawIndexedInstanced",
    "ExecuteIndirect",
    "Dispatch",
    "CopyBufferRegion",
    "CopyTextureRegion",
    "CopyResource",
    "CopyTiles",
    "ResolveSubresource",
    "ClearRenderTargetView",
    "ClearUnorderedAccessView",
    "ClearDepthStencilView",
    "ResourceBarrier",
    "ExecuteBundle",
    "Present",
    "ResolveQueryData",
    "BeginSubmission",
    "EndSubmission",
    "DecodeFrame",
    "ProcessFrames",
    "AtomicCopyBufferUint",
    "AtomicCopyBufferUint64",
    "ResolveSubresourceRegion",
    "WriteBufferImmediate",
    "DecodeFrame1",
    "SetProtectedResourceSession",
    "DecodeFrame2",
    "ProcessFrames1",
    "BuildRaytracingAccelerationStructure",
    "EmitRaytracingAccelerationStructurePostbuildInfo",
    "CopyRaytracingAccelerationStructure",
    "DispatchRays",
    "InitializeMetaCommand",
    "ExecuteMetaCommand",
    "EstimateMotion",
    "ResolveMotionVectorHeap",
    "SetPipelineState1",
    "InitializeExtensionCommand",
    "ExecuteExtensionCommand",
    "DispatchMesh",
    "EncodeFrame",
    "ResolveEncoderOutputMetadata",
    "Barrier",
];

/// The name of operation `op` in Direct3D 12's command record, or `op N` for one this build does
/// not name.
#[must_use]
pub fn breadcrumb_op_name(op: i32) -> String {
    usize::try_from(op)
        .ok()
        .and_then(|i| BREADCRUMB_OPS.get(i))
        .map_or_else(|| format!("op {op}"), |name| (*name).to_owned())
}

/// One command list in the device's record of what it last ran: its name if it has one, the
/// operations recorded into it in order, and how many of them the device finished.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BreadcrumbList {
    pub name: Option<String>,
    pub ops: Vec<i32>,
    pub completed: u32,
}

/// The device's record of the last commands, as one line: in the first list the device did not
/// finish, the last operation it finished and the one it did not; and the address of a page fault,
/// if it had one. Empty when the record says nothing.
#[must_use]
pub fn breadcrumb_summary(lists: &[BreadcrumbList], page_fault: Option<u64>) -> String {
    let mut parts = Vec::new();
    if let Some(list) = lists.iter().find(|l| (l.completed as usize) < l.ops.len()) {
        let done = list.completed as usize;
        let last = done
            .checked_sub(1)
            .and_then(|i| list.ops.get(i))
            .map_or_else(|| "nothing".to_owned(), |op| breadcrumb_op_name(*op));
        let next = list
            .ops
            .get(done)
            .map_or_else(String::new, |op| breadcrumb_op_name(*op));
        let name = list
            .name
            .as_deref()
            .map_or_else(String::new, |n| format!(" in {n}"));
        parts.push(format!(
            "last finished {last}, then {next}{name} ({done} of {})",
            list.ops.len()
        ));
    }
    if let Some(at) = page_fault.filter(|at| *at != 0) {
        parts.push(format!("page fault at {at:#X}"));
    }
    parts.join("; ")
}

/// The kinds of address Vulkan's fault report names, by their number.
#[must_use]
pub fn fault_address_kind(kind: i32) -> &'static str {
    match kind {
        1 => "invalid read",
        2 => "invalid write",
        3 => "invalid execute",
        4 => "instruction pointer (unknown)",
        5 => "instruction pointer (invalid)",
        6 => "instruction pointer (fault)",
        _ => "address",
    }
}

/// What Vulkan's fault report says, as one line: its description, each address with its kind
/// (`(kind, address, precision)`), and each vendor record (`(description, code, data)`). Empty when
/// the report says nothing.
#[must_use]
pub fn fault_summary(
    description: &str,
    addresses: &[(i32, u64, u64)],
    vendor: &[(String, u64, u64)],
) -> String {
    let mut parts = Vec::new();
    let description = description.trim();
    if !description.is_empty() {
        parts.push(description.to_owned());
    }
    for (kind, at, precision) in addresses {
        let mut part = format!("{} at {at:#X}", fault_address_kind(*kind));
        if *precision > 1 {
            part.push_str(&format!(" (to {precision} bytes)"));
        }
        parts.push(part);
    }
    for (text, code, data) in vendor {
        parts.push(format!(
            "vendor {}: code {code:#X}, data {data:#X}",
            text.trim()
        ));
    }
    parts.join("; ")
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the words a lost device is reported in; the client's exit on one is
    //! asserted through the frame loop).
    use super::*;

    #[allow(clippy::cast_possible_wrap)]
    const fn hresult(code: u32) -> i32 {
        code as i32
    }

    #[test]
    fn the_four_device_loss_answers_are_named_and_nothing_else_is_a_loss() {
        assert_eq!(
            dxgi_loss_name(hresult(0x887A_0005)),
            Some("DXGI_ERROR_DEVICE_REMOVED")
        );
        assert_eq!(
            dxgi_loss_name(hresult(0x887A_0006)),
            Some("DXGI_ERROR_DEVICE_HUNG")
        );
        assert_eq!(
            dxgi_loss_name(hresult(0x887A_0007)),
            Some("DXGI_ERROR_DEVICE_RESET")
        );
        assert_eq!(
            dxgi_loss_name(hresult(0x887A_0020)),
            Some("DXGI_ERROR_DRIVER_INTERNAL_ERROR")
        );
        // Out of memory, an invalid call and success are failures or not, but not a lost device.
        for code in [0x8007_000E, 0x887A_0001, 0x0000_0000, 0x887A_0004] {
            assert_eq!(dxgi_loss_name(hresult(code)), None, "{code:#X}");
            assert!(dxgi_lost("Present", hresult(code)).is_none());
        }
    }

    #[test]
    fn a_lost_device_error_names_the_call_and_the_answer() {
        let e = dxgi_lost("Present", hresult(0x887A_0006));
        assert!(
            matches!(&e, Some(RenderError::DeviceLost { reason }) if reason == "Present: DXGI_ERROR_DEVICE_HUNG"),
            "{e:?}"
        );
        assert_eq!(
            e.map(|e| e.to_string()).unwrap_or_default(),
            "the graphics device was lost: Present: DXGI_ERROR_DEVICE_HUNG"
        );
    }

    #[test]
    fn the_removal_reason_is_named_or_given_in_hex() {
        assert_eq!(
            with_removal_reason(
                "Present: DXGI_ERROR_DEVICE_REMOVED",
                hresult(0x887A_0006),
                ""
            ),
            "Present: DXGI_ERROR_DEVICE_REMOVED; removal reason DXGI_ERROR_DEVICE_HUNG"
        );
        assert_eq!(removal_reason_name(0), "none given");
        assert_eq!(removal_reason_name(hresult(0x8007_000E)), "E_OUTOFMEMORY");
        assert_eq!(removal_reason_name(hresult(0x8000_4005)), "0x80004005");
        assert_eq!(
            with_removal_reason("Signal: DXGI_ERROR_DEVICE_RESET", hresult(0x887A_0007), "x"),
            "Signal: DXGI_ERROR_DEVICE_RESET; removal reason DXGI_ERROR_DEVICE_RESET; x"
        );
    }

    #[test]
    fn the_command_record_names_the_last_finished_operation_of_the_first_unfinished_list() {
        let lists = [
            BreadcrumbList {
                name: Some("ui".into()),
                ops: vec![15, 3, 17],
                completed: 3,
            },
            BreadcrumbList {
                name: Some("remaster".into()),
                ops: vec![15, 6, 5, 15],
                completed: 2,
            },
        ];
        assert_eq!(
            breadcrumb_summary(&lists, Some(0x1_2340_0000)),
            "last finished Dispatch, then ExecuteIndirect in remaster (2 of 4); page fault at 0x123400000"
        );
        // A list that finished nothing, and no fault.
        let fresh = [BreadcrumbList {
            name: None,
            ops: vec![3],
            completed: 0,
        }];
        assert_eq!(
            breadcrumb_summary(&fresh, Some(0)),
            "last finished nothing, then DrawInstanced (0 of 1)"
        );
        assert_eq!(breadcrumb_summary(&lists[..1], None), "");
        assert_eq!(breadcrumb_op_name(45), "Barrier");
        assert_eq!(breadcrumb_op_name(99), "op 99");
    }

    #[test]
    fn the_fault_report_names_each_address_and_vendor_record() {
        assert_eq!(
            fault_summary(
                "page fault ",
                &[(1, 0xDEAD_0000, 4096), (6, 0x7FF0, 0)],
                &[("ring timeout".into(), 7, 0x10)]
            ),
            "page fault; invalid read at 0xDEAD0000 (to 4096 bytes); instruction pointer (fault) at 0x7FF0; vendor ring timeout: code 0x7, data 0x10"
        );
        assert_eq!(fault_summary("", &[], &[]), "");
    }
}
