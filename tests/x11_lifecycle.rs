#![cfg(feature = "x11rb-client")]

use std::rc::Rc;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConnectionExt, CreateWindowAux, EventMask, PropMode,
    SelectionNotifyEvent, WindowClass,
};
use x11rb::protocol::Event;
use x11rb::wrapper::ConnectionExt as _;
use zed_xim::x11rb::{HasConnection, X11rbClient};
use zed_xim::{Client, ClientError, ClientHandler};

struct Handler;
impl<C: Client> ClientHandler<C> for Handler {}

/// Run on a dedicated Xvfb display: this fixture owns the root's XIM_SERVERS.
#[test]
#[ignore = "requires an isolated X11 display"]
fn failed_and_successful_clients_release_only_their_transport_windows() {
    let display = std::env::var("XIM_TEST_DISPLAY").expect("isolated XIM_TEST_DISPLAY");
    let (connection, screen) = x11rb::connect(Some(&display)).unwrap();
    check_lifecycle(connection, screen);
    #[cfg(feature = "x11rb-xcb")]
    {
        let display = std::ffi::CString::new(display).unwrap();
        let (connection, screen) = x11rb::xcb_ffi::XCBConnection::connect(Some(&display)).unwrap();
        check_lifecycle(connection, screen);
    }
}

fn check_lifecycle<C: Connection + HasConnection<Connection = C>>(connection: C, screen: usize) {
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
    let create_window = || {
        let id = connection.generate_id().unwrap();
        connection
            .create_window(
                0,
                id,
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
        id
    };
    let server_window = create_window();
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
    assert_disconnected(&*connection, &mut client);
    drop(client);
    assert_eq!(children().len(), initial.len() - 1);
    assert!(matches!(
        X11rbClient::init(connection.clone(), screen, Some("xim-test")),
        Err(ClientError::NoXimServer)
    ));
    assert_eq!(children().len(), initial.len() - 1);

    // A new owner can reuse the selection on the same application connection.
    let replacement = create_window();
    connection
        .set_selection_owner(replacement, server_atom, x11rb::CURRENT_TIME)
        .unwrap()
        .check()
        .unwrap();
    let transport = create_window();
    let baseline = children();
    let start = || {
        let client = X11rbClient::init(connection.clone(), screen, Some("xim-test")).unwrap();
        let requestor = children()
            .into_iter()
            .find(|id| !baseline.contains(id))
            .unwrap();
        (client, requestor)
    };

    let (mut client, requestor) = start();
    let rejected = Event::SelectionNotify(SelectionNotifyEvent {
        requestor,
        selection: server_atom,
        property: x11rb::NONE,
        ..Default::default()
    });
    assert!(matches!(
        client.filter_event(&rejected, &mut Handler),
        Err(ClientError::InvalidReply)
    ));
    drop(client);
    assert_eq!(children(), baseline);

    let (mut client, requestor) = start();
    // A server may keep the owner alive and retire only the transport.
    let xconnect = connection
        .intern_atom(false, b"_XIM_XCONNECT")
        .unwrap()
        .reply()
        .unwrap()
        .atom;
    let reply = Event::ClientMessage(ClientMessageEvent::new(
        32,
        requestor,
        xconnect,
        [transport, 0, 0, 20, 0],
    ));
    assert!(client.filter_event(&reply, &mut Handler).unwrap());
    connection
        .destroy_window(transport)
        .unwrap()
        .check()
        .unwrap();
    assert_disconnected(&*connection, &mut client);
    drop(client);
    assert!(children().contains(&replacement));
    assert_eq!(children().len(), initial.len());
}

fn assert_disconnected<C: Connection + HasConnection<Connection = C>>(
    connection: &C,
    client: &mut X11rbClient<Rc<C>>,
) {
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
        "server window destruction must invalidate the client"
    );
}
