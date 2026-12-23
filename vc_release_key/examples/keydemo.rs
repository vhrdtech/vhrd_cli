//! Opens the key `demo.key` of the entry `Demo signing key` in a KeePassXC database and prints its public key:
//! `keydemo keys.kdbx`.

use std::error::Error;

use vc_prompt::{Frame, Person as _, Terminal};
use vc_release_key::Attachment;

fn main() -> Result<(), Box<dyn Error>> {
    let database = std::env::args_os()
        .nth(1)
        .ok_or("usage: keydemo DATABASE")?;
    let mut person = Terminal::new()?;
    let attachment = Attachment::new(database, "Demo signing key", "demo.key");
    attachment.check()?;

    let shown = attachment.database().display().to_string();
    person.show(
        &Frame::new("Your turn: the password of the KeePassXC database")
            .text("The signing key is an attachment in this database.")
            .field("Database", shown),
    );
    let text = attachment.ask(&mut person, "Database password")?;
    person.show(
        &Frame::new("Your turn: the password of the signing key")
            .text("The key has a password of its own. Opening it takes a moment, on purpose."),
    );
    let key = text.ask_open(&mut person, "Key password")?;
    println!(
        "public key {}",
        minisign::PublicKey::from_secret_key(&key)?.to_base64()
    );
    Ok(())
}
