//! A frame, a password and a question, as a tool asks them before it publishes. The password is `correct horse`.

use vc_prompt::{Frame, Person as _, PromptError, Terminal, confirm, password};

fn main() -> Result<(), PromptError> {
    let mut person = Terminal::new()?;
    person.show(
        &Frame::new("Your turn: the key's password")
            .text("The key signs the release. Its password opens it once.")
            .field("Release", "1.2.3")
            .field("File", "tool-1.2.3.bin"),
    );
    password(&mut person, "Key password", |typed| {
        Ok::<_, PromptError>((*typed == "correct horse").then_some(()))
    })?;
    if confirm(&mut person, "Publish 1.2.3?")? {
        println!("published");
    } else {
        println!("not published");
    }
    Ok(())
}
