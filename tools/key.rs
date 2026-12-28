// Однократное создание пароля отладочного ключа. Путь задаёт оператор.
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;

fn main() -> io::Result<()> {
    let path = std::env::args_os()
        .nth(1)
        .expect("Укажите путь нового файла");
    let mut random = [0; 32];
    File::open("/dev/urandom")?.read_exact(&mut random)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    for byte in random {
        write!(file, "{byte:02x}")?;
    }
    writeln!(file)
}
