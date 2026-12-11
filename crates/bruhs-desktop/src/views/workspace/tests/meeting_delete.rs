//! Delete meeting on desktop: it asks first, a refused delete keeps the
//! meeting, and a confirmed one leaves its page and forgets it in folders
//! while notes linked to it keep their link. The server is a local mock.

use super::*;
use crate::views::meetings_hub::{MEETING_DELETE_FAILED, MEETING_DELETE_LIVE};
use bruhs_mock_http::{
    matchers::{method, path},
    Mock, MockServer, ResponseTemplate,
};
use bruhs_models::{MeetingFolder, MeetingFolderItem, MeetingNote, MeetingStatus};

fn click(cx: &mut gpui::VisualTestContext, selector: &'static str) {
    click_debug_selector(cx, selector);
    cx.run_until_parked();
}

#[gpui::test]
async fn delete_meeting_asks_first_and_keeps_notes(cx: &mut gpui::TestAppContext) {
    cx.executor().allow_parking();
    let (workspace, cx, _, _) = thread_menu_workspace(cx);
    cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
    let server = MockServer::start().await;
    let mut meeting = bruhs_models::Meeting::new("Quarterly review", 1_700_000_000_000.0);
    meeting.status = MeetingStatus::Ended;
    meeting.ended_at_ms = Some(1_700_000_600_000.0);
    let id = meeting.id.clone();
    let route = format!("/api/meetings/{id}");
    // The first delete is refused, the second succeeds.
    Mock::given(method("DELETE"))
        .and(path(route.clone()))
        .respond_with(ResponseTemplate::new(500))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path(route))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;
    let hub = workspace.read_with(cx, |ws, _| ws.meetings_hub.clone());
    workspace.update_in(cx, |ws, _, cx| {
        ws.meetings_hub.update(cx, |hub, _| {
            hub.set_people_test_client(
                crate::server_client::ServerClient::new(server.uri(), "http://127.0.0.1:9")
                    .expect("mock client"),
            );
            hub.meetings = vec![meeting.clone()];
        });
        let mut folder = MeetingFolder::new("folder", "Reviews");
        folder.toggle(MeetingFolderItem::Meeting(id.clone()));
        ws.meeting_folders = vec![folder];
        ws.meeting_notes = vec![MeetingNote {
            id: "note".into(),
            title: "Prep".into(),
            body: "Bring the numbers.".into(),
            created_at: 0,
            updated_at: 0,
            recording_id: Some(id.clone()),
        }];
        ws.active_view = AppView::MeetingDetail {
            meeting_id: id.clone(),
        };
        cx.notify();
    });
    cx.run_until_parked();

    // More actions, Delete meeting: a confirmation, nothing sent yet.
    click(cx, "desktop-meeting-more-actions");
    click(cx, "desktop-meeting-more-actions-option-delete");
    workspace.read_with(cx, |ws, _| {
        assert!(matches!(
            ws.overlay,
            Some(Overlay::RecordDeleteConfirm {
                target: crate::views::workspace::RecordDeleteTarget::Meeting(_)
            })
        ));
    });
    assert!(server.received_requests().await.unwrap().is_empty());
    // Cancel keeps it.
    click(cx, "desktop-record-delete-cancel");
    workspace.read_with(cx, |ws, _| assert_eq!(ws.overlay, None));
    assert!(server.received_requests().await.unwrap().is_empty());

    // A refused delete says so and changes nothing.
    click(cx, "desktop-meeting-more-actions");
    click(cx, "desktop-meeting-more-actions-option-delete");
    click(cx, "desktop-record-delete-confirm");
    cx.condition(&hub, |hub, _| {
        hub.notice
            .as_ref()
            .is_some_and(|notice| notice.message == MEETING_DELETE_FAILED)
    })
    .await;
    workspace.read_with(cx, |ws, cx| {
        assert!(ws.meetings_hub.read(cx).meeting(&id).is_some());
        assert_eq!(
            ws.active_view,
            AppView::MeetingDetail {
                meeting_id: id.clone()
            }
        );
        assert!(ws.meeting_folders[0].contains(&MeetingFolderItem::Meeting(id.clone())));
    });

    // Confirmed and accepted: gone from the hub, its page and its folder.
    click(cx, "desktop-meeting-more-actions");
    click(cx, "desktop-meeting-more-actions-option-delete");
    click(cx, "desktop-record-delete-confirm");
    cx.condition(&hub, |hub, _| hub.meetings.is_empty()).await;
    cx.run_until_parked();
    workspace.read_with(cx, |ws, cx| {
        assert_eq!(ws.active_view, AppView::Meetings);
        assert!(!ws.meeting_folders[0].contains(&MeetingFolderItem::Meeting(id.clone())));
        assert_eq!(
            ws.meeting_notes[0].recording_id.as_deref(),
            Some(id.as_str()),
            "a linked note keeps its link and says the recording is gone"
        );
        assert_eq!(
            ws.snapshot(cx).meeting_folders,
            ws.meeting_folders,
            "the folder change is saved"
        );
    });
    assert_eq!(server.received_requests().await.unwrap().len(), 2);
}

/// A meeting that is recording has no Delete meeting, and the hub refuses
/// one asked for anyway.
#[gpui::test]
fn a_recording_meeting_cannot_be_deleted(cx: &mut gpui::TestAppContext) {
    let (workspace, cx, _, _) = thread_menu_workspace(cx);
    cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
    let meeting = bruhs_models::Meeting::new("Standup", 1_700_000_000_000.0);
    let id = meeting.id.clone();
    let hub = workspace.read_with(cx, |ws, _| ws.meetings_hub.clone());
    workspace.update_in(cx, |ws, _, cx| {
        ws.meetings_hub.update(cx, |hub, _| {
            hub.meetings = vec![meeting.clone()];
            hub.live_meeting_id = Some(id.clone());
        });
        ws.active_view = AppView::MeetingDetail {
            meeting_id: id.clone(),
        };
        cx.notify();
    });
    cx.run_until_parked();
    click(cx, "desktop-meeting-more-actions");
    assert_no_rendered_bounds(cx, "desktop-meeting-more-actions-option-delete");
    hub.update(cx, |hub, cx| hub.delete_meeting(id.clone(), cx));
    cx.run_until_parked();
    hub.read_with(cx, |hub, _| {
        assert!(hub.meeting(&id).is_some());
        assert_eq!(
            hub.notice.as_ref().map(|notice| notice.message.as_str()),
            Some(MEETING_DELETE_LIVE)
        );
    });
}
