//! One exchange on a fresh server with the default job size limit.
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    time::Duration,
};

const LIMIT: Duration = Duration::from_secs(10);

pub fn connect(address: SocketAddr) -> TcpStream {
    let stream = TcpStream::connect_timeout(&address, LIMIT).unwrap();
    stream.set_read_timeout(Some(LIMIT)).unwrap();
    stream.set_write_timeout(Some(LIMIT)).unwrap();
    stream
}

fn receive(socket: &mut TcpStream, expected: &[u8]) {
    let mut actual = vec![0; expected.len()];
    socket.read_exact(&mut actual).unwrap();
    // A long binary reply should identify its first different byte.
    if let Some(i) = actual.iter().zip(expected).position(|(a, b)| a != b) {
        panic!("byte {i} was {}, expected {}", actual[i], expected[i]);
    }
}

fn reply(socket: &mut TcpStream, command: &[u8], expected: &[u8]) {
    socket.write_all(command).unwrap();
    receive(socket, expected);
}

pub fn exchange(address: SocketAddr) {
    let mut partial = connect(address);
    reply(&mut partial, b"peek-ready\r\npu", b"NOT_FOUND\r\n");

    let mut writer = connect(address);
    let mut reader = connect(address);
    reply(
        &mut writer,
        b"put 4 0 1 5\r\n\0\xff\r\nx\r\nput 2 900 1 1\r\nA\r\nput 1 600 1 1\r\nB\r\n",
        b"INSERTED 1\r\nINSERTED 2\r\nINSERTED 3\r\n",
    );
    reply(
        &mut reader,
        b"peek 1\r\npeek-delayed\r\npeek-buried\r\n",
        b"FOUND 1 5\r\n\0\xff\r\nx\r\nFOUND 3 1\r\nB\r\nNOT_FOUND\r\n",
    );
    reply(
        &mut partial,
        b"t 4 0 1 0\r\n\r\nkick 1\r\npeek-ready\r\nkick-job 2\r\nkick 7\r\n",
        b"INSERTED 4\r\nKICKED 1\r\nFOUND 3 1\r\nB\r\nKICKED\r\nKICKED 0\r\n",
    );
    reply(
        &mut reader,
        b"delete 3\r\npeek-ready\r\ndelete 2\r\npeek-ready\r\ndelete 1\r\npeek-ready\r\n",
        b"DELETED\r\nFOUND 2 1\r\nA\r\nDELETED\r\nFOUND 1 5\r\n\0\xff\r\nx\r\nDELETED\r\nFOUND 4 0\r\n\r\n",
    );

    // A job spanning multiple socket reads includes every possible byte.
    let bytes: Vec<u8> = (0..65535).map(|i| i as u8).collect();
    writer.write_all(b"put 0 0 2 65535\r\n").unwrap();
    writer.write_all(&bytes).unwrap();
    reply(
        &mut writer,
        b"\r\npeek 1\r\n",
        b"INSERTED 5\r\nNOT_FOUND\r\n",
    );
    reply(&mut reader, b"peek-ready\r\n", b"FOUND 5 65535\r\n");
    receive(&mut reader, &bytes);
    receive(&mut reader, b"\r\n");
    reply(
        &mut partial,
        b"delete 5\r\ndelete 5\r\npeek 4\r\n",
        b"DELETED\r\nNOT_FOUND\r\nFOUND 4 0\r\n\r\n",
    );
    // A valid header spends ID 6 even though its trailer is bad.
    reply(
        &mut writer,
        b"put 0 0 1 1\r\nx!!put 1 0 1 1\r\ny\r\n",
        b"EXPECTED_CRLF\r\nINSERTED 7\r\n",
    );
    reply(
        &mut reader,
        b"peek 6\r\npeek 7\r\n",
        b"NOT_FOUND\r\nFOUND 7 1\r\ny\r\n",
    );
    // Neither a malformed header nor an oversized put spends an ID.
    reply(&mut writer, b"put x 0 1 1\r\n", b"BAD_FORMAT\r\n");
    writer.write_all(b"put 0 0 1 65536\r\n").unwrap();
    writer.write_all(&bytes).unwrap();
    reply(
        &mut writer,
        b"z\r\nput 1 0 1 1\r\nz\r\n",
        b"JOB_TOO_BIG\r\nINSERTED 8\r\n",
    );
    for mut socket in [partial, writer, reader] {
        socket.write_all(b"quit\r\n").unwrap();
        assert_eq!(socket.read(&mut [0]).unwrap(), 0);
    }
}
