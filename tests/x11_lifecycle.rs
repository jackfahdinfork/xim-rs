#![cfg(feature = "x11rb-client")]

use std::rc::Rc;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt, CreateWindowAux, EventMask, PropMode, WindowClass,
};
use x11rb::wrapper::ConnectionExt as _;
use zed_xim::x11rb::X11rbClient;
use zed_xim::{Client, ClientError, ClientHandler};

struct Handler;
impl<C: Client> ClientHandler<C> for Handler {}

/// Run on a dedicated Xvfb display: this fixture owns the root's XIM_SERVERS.
#[test]
#[ignore = "requires an isolated X11 display"]
fn failed_and_successful_clients_release_only_their_transport_windows() {
    let display = std::env::var("XIM_TEST_DISPLAY").expect("isolated XIM_TEST_DISPLAY");
    let (connection, screen) = x11rb::connect(Some(&display)).unwrap();
    let connection = Rc::new(connection);
    let root = connection.setup().roots[screen].root;
    let servers = connection
        .intern_atom(false, b"XIM_SERVERS")
        .unwrap()
        .reply()
        .unwrap()
        .atom;
    let server_atom = connection
        .intern_atom(false, b"@server=xim-test")
        .unwrap()
        .reply()
        .unwrap()
        .atom;
    let server_window = connection.generate_id().unwrap();
    connection
        .create_window(
            0,
            server_window,
            root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
        )
        .unwrap()
        .check()
        .unwrap();
    connection
        .set_selection_owner(server_window, server_atom, x11rb::CURRENT_TIME)
        .unwrap()
        .check()
        .unwrap();
    connection
        .change_property32(
            PropMode::REPLACE,
            root,
            servers,
            AtomEnum::ATOM,
            &[server_atom],
        )
        .unwrap()
        .check()
        .unwrap();
    let children = || {
        connection
            .query_tree(root)
            .unwrap()
            .reply()
            .unwrap()
            .children
    };
    let initial = children();
    for _ in 0..100 {
        assert!(X11rbClient::init(connection.clone(), screen, Some("missing-server")).is_err());
        assert_eq!(children(), initial);
        let client = X11rbClient::init(connection.clone(), screen, Some("xim-test")).unwrap();
        assert_eq!(children().len(), initial.len() + 1);
        drop(client);
        assert_eq!(children(), initial);
    }
    // The application's connection and the input method's window remain usable.
    let mask = connection
        .get_window_attributes(server_window)
        .unwrap()
        .reply()
        .unwrap()
        .your_event_mask;
    assert!(mask.contains(EventMask::PROPERTY_CHANGE | EventMask::STRUCTURE_NOTIFY));
    let mut client = X11rbClient::init(connection.clone(), screen, Some("xim-test")).unwrap();
    connection
        .destroy_window(server_window)
        .unwrap()
        .check()
        .unwrap();
    let mut disconnected = false;
    while let Some(event) = connection.poll_for_event().unwrap() {
        if matches!(
            client.filter_event(&event, &mut Handler),
            Err(ClientError::NoXimServer)
        ) {
            disconnected = true;
            break;
        }
    }
    assert!(
        disconnected,
        "server owner destruction must invalidate the client"
    );
    drop(client);
    assert_eq!(children().len(), initial.len() - 1);
    assert!(matches!(
        X11rbClient::init(connection.clone(), screen, Some("xim-test")),
        Err(ClientError::NoXimServer)
    ));
    assert_eq!(children().len(), initial.len() - 1);
}
