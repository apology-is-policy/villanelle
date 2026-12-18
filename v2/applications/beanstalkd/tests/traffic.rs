//! One exchange on a fresh server with the default job size limit.
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    time::{Duration, Instant},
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

// The span around the put and the reply bounds the one field that
// depends on the wall clock. Check every other byte, including both
// occurrences of CR LF and the last LF inside the document.
fn report(socket: &mut TcpStream) {
    let start = Instant::now();
    reply(
        socket,
        b"put 13 0 0 1\r\nz\r\nstats-job 9\r\nlist-tube-used\r\n",
        b"INSERTED 9\r\nOK ",
    );
    let mut size = String::new();
    loop {
        let mut b = [0];
        socket.read_exact(&mut b).unwrap();
        if b[0] == b'\r' {
            break;
        }
        assert!(b[0].is_ascii_digit() && size.len() < 4);
        size.push(char::from(b[0]));
    }
    receive(socket, b"\n");
    let mut body = vec![0; size.parse().unwrap()];
    socket.read_exact(&mut body).unwrap();
    let elapsed = start.elapsed().as_secs();
    let body = String::from_utf8(body).unwrap();
    let age = body
        .lines()
        .find_map(|line| line.strip_prefix("age: "))
        .unwrap()
        .parse::<u64>()
        .unwrap();
    assert!(age <= elapsed);
    let expected = format!(
        "---\nid: 9\ntube: \"default\"\nstate: ready\npri: 13\nage: {age}\ndelay: 0\n\
         ttr: 1\ntime-left: 0\nfile: 0\nreserves: 0\ntimeouts: 0\nreleases: 0\n\
         buries: 0\nkicks: 0\n"
    );
    assert_eq!(size, expected.len().to_string());
    assert_eq!(body, expected);
    receive(socket, b"\r\nUSING default\r\n");
}

// All ready jobs here are urgent. No client has reserved or buried a job.
fn tube(socket: &mut TcpStream, clients: u32, ready: u64, delayed: u64, deleted: u64, pauses: u64) {
    let total = ready + delayed + deleted;
    let body = format!(
        "---\nname: \"default\"\ncurrent-jobs-urgent: {ready}\ncurrent-jobs-ready: {ready}\n\
         current-jobs-reserved: 0\ncurrent-jobs-delayed: {delayed}\ncurrent-jobs-buried: 0\n\
         total-jobs: {total}\ncurrent-using: {clients}\ncurrent-watching: {clients}\n\
         current-waiting: 0\ncmd-delete: {deleted}\ncmd-pause-tube: {pauses}\n\
         pause: 0\npause-time-left: 0\n"
    );
    let answer = format!(
        "NOT_FOUND\r\nOK {}\r\n{body}\r\nUSING default\r\n",
        body.len()
    );
    reply(
        socket,
        b"stats-tube absent\r\nstats-tube default\r\nlist-tube-used\r\n",
        answer.as_bytes(),
    );
}

fn quit(mut socket: TcpStream) {
    socket.write_all(b"quit\r\n").unwrap();
    assert_eq!(socket.read(&mut [0]).unwrap(), 0);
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
    tube(&mut reader, 3, 1, 2, 0, 0);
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
    reply(
        &mut partial,
        b"use default\r\nwatch default\r\nwatch default\r\nignore other\r\nignore default\r\n",
        b"USING default\r\nWATCHING 1\r\nWATCHING 1\r\nWATCHING 1\r\nNOT_IGNORED\r\n",
    );
    reply(
        &mut partial,
        b"list-tubes\r\nlist-tubes-watched\r\nlist-tube-used\r\n",
        b"OK 14\r\n---\n- default\n\r\nOK 14\r\n---\n- default\n\r\nUSING default\r\n",
    );
    reply(
        &mut reader,
        b"pause-tube Default 1\r\npause-tube default 0\r\nstats-job 5\r\n",
        b"NOT_FOUND\r\nPAUSED\r\nNOT_FOUND\r\n",
    );
    report(&mut writer);
    // Each EOF confirms that the last peer has been closed.
    tube(&mut partial, 3, 4, 0, 4, 1);
    quit(partial);
    tube(&mut writer, 2, 4, 0, 4, 1);
    quit(writer);
    tube(&mut reader, 1, 4, 0, 4, 1);
    quit(reader);
}
