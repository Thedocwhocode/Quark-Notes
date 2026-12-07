# Changelog (English)

**[Português](CHANGELOG.md) · English · [Español](CHANGELOG.es.md) · [简体中文](CHANGELOG.zh-CN.md)**

What changed in each version of Quark Notes, in plain language, newest first.
This is the translation of the version notes that used to live in the English
README. The [Portuguese CHANGELOG](CHANGELOG.md) is the reference and also carries
the technical sections (files and functions) for each version.

Back to the [README](README.en.md).

## Bugs and adjustments by version

### v0.9.67: devices give back what a restored server lost, and backups go into a locked vault

- **If the server comes back from a backup, devices give back on their own what it lost.** Until now, whatever a device had handed to the server after the last backup stayed only on the devices that saw it, if that backup ever had to be restored. Now the server stamps its data with a mark the backup does not carry; restored data gets a new mark, and each device, when it logs in, notices the change and sends again everything it holds: edits, new notes, the keys of its notes, the invites of the people in them, the people it removed, the devices it revoked, the notes it deleted for good and the history cleanups ("forget earlier versions") the backup had undone. What the server already had changes nothing. It is like a shop whose ledger burned and came back from last month's photocopy: every customer who notices the new stamp on the cover hands in a copy of every receipt they keep, and the ones the ledger already lists are set aside.
- **A revoked device stays locked out, even if the backup never knew it.** If you revoked a device that had not logged in to the server since the backup, the restored server keeps it as revoked and turns it away when it tries to log in. And an old key sent again step by step only goes to people who were already on the note back then, never to someone who joined later. It is like a front desk that receives the list of cancelled badges again: the badge is stopped even if the new guard never saw it, and the key to the old room does not go to the employee who arrived later.
- **A device also distrusts a log that is too short.** If the data comes back from a backup some other way, without the new mark, but the server's log ends before the point the device had already read, it sends everything again just the same. It is like a reader who finds the book has fewer pages than the one they stopped at: something was torn out.
- **One backup a day, in a vault that even an intruder on the server cannot open or delete.** Whoever runs the server can turn on a service that, once a day, copies the database, encrypts the copy for a key kept off the server and sends it to cloud storage that will not let anything it received be deleted or replaced before its time. It is the bank's night deposit box: the shopkeeper drops the envelope through the slot and has no key to take anything out, and neither does a thief who robs the shop.
- **The restore is rehearsed on every code change.** An automatic test makes a backup, checks that nothing in it is readable, that a tampered copy is refused and that restoring into an empty database gives back the same data and lets the server start. Like a fire drill: the plan only counts if it was tested before the day.
- **Update the server and every device together.** This version talks to the server over a new protocol (14). An older device facing a restored server would wait for the log to grow back to where it stopped, without seeing what was written after the restore.

### v0.9.66: the sync server keeps a security log and raises alerts

- **The sync server now keeps an incident book.** Each time someone tries to log in with a forged login, an account goes past its space, a device sends something against the rules or one address knocks too many times, the server writes it down: the time, the kind, the address it came from and why. It never writes what was inside, any key or the whole identifier of an account or note (at most its start, to tell one from another). It is like the night porter's book: every knock on a locked door is written down with the door it came from, never with what the visitor carried.
- **When the knocks pile up, an alarm goes off.** If one kind of event passes a ceiling within a few minutes (for example, 20 refused logins in 5 minutes, counting them all), the server writes a prominent alert in its log. So that a whole night of knocking does not wake the caretaker every five minutes, the same alarm stays quiet for an hour after it rings; the events are still written down.
- **An internal panel shows the numbers, away from the street door.** Whoever runs the server can see how many events of each kind happened since it started, on a page that only exists at an internal address, never at the public address the apps use: the numbers would tell whoever is probing how far the probe has got.
- **A plan for bad days, written before it is needed.** The new incident runbook (in Portuguese, `docs/ROTEIRO-DE-INCIDENTE.md`) says what each alarm usually means, what to look at first and what to do, and also the steps if the server looks broken into or a device is stolen. Like a hospital's evacuation plan, it is worth something because it was written and rehearsed calmly.
- **The runbook is frank about what an old backup does not bring back.** If the server ever has to go back to yesterday's backup, what the devices had already handed over after it does not return to the server by itself: it is still kept on the devices that saw it, but they do not send again what the server had already received. The runbook says to tell people and to check this when restoring, and the automatic resend comes with the immutable backup, the next part of this deliverable. It is like a postman who already delivered the letter: if the post office loses its record, he does not know he must bring it again.
- **Nothing changes for people using the app or for sync.** Notes stay end-to-end encrypted, and the server sees nothing new. This version talks to v0.9.65 servers and devices.

### v0.9.65: "Save copy" can ask the computer's antivirus first

- **"Save copy" can ask the computer's own antivirus to look at the file first.** The app brings no antivirus of its own: it knows how to knock on the door of the one already installed. If the computer runs ClamAV (Linux or macOS) or Microsoft Defender (Windows), the save dialog shows "Check with ClamAV before saving" (or with Defender). It is like asking the building's security guard to look at a parcel before it goes out the door: the app hires no guard, it just calls the one already working there.
- **With ClamAV, the file never leaves the computer, and the check comes ticked.** The app talks to ClamAV through its local channel, and only trusts a channel kept in a folder of the system or of the antivirus itself, where no other user and no group can write, so no other program can pose as the antivirus to read the file. Like a mailbox, it is only as safe as the hallway it stands in. The channel's owner must also be trusted on its own (the system, the ClamAV account or you), and the whole way to it is checked, shortcuts along it included, so nobody can swap a shortcut for one leading to a channel of their own. The app also keeps the real address of the channel it checked (not a shortcut to it, which someone could point elsewhere later), and every step of the conversation, connecting included, has a deadline. A stuck antivirus cannot pile up waiting attempts either: at most four attempts to connect to it wait at once, stuck or not, even when many checks start together (a conversation already connected takes no place). A new check waits its turn within its own deadline, and if all four are stuck it gives up at once, like not dialing again a number that only rings busy while four earlier calls still ring.
- **With Defender, the app warns when the file may go to Microsoft.** Depending on how Windows is set up (cloud protection and sample submission), Defender may send the file to Microsoft for analysis. The app reads those settings every time the dialog opens; if sending is possible, it says so in those words and leaves the check unticked, for the person to tick only if they agree, that one time. The text is also honest about a limit: Windows' real-time protection follows the same settings and may look at the copy as soon as it is saved to disk, ticked or not; the app's option asks for an explicit check, it does not stop Windows from doing its own job. If Defender is off, another antivirus has put it in passive mode (or any mode other than normal), or the app cannot read which mode it is in, the app does not use it. The copy Defender reads sits in a folder of the app's own (not the shared temporary folder), made only when Defender needs it, and is deleted at the end; if the app is forced closed midway, the leftover is deleted by a Defender check made more than ten minutes later.
- **The save button waits until the app knows whether there is an antivirus.** While it looks (on Windows, reading Defender's settings takes a few seconds), the dialog says "Looking for this computer's antivirus…" and the button is locked, so a quick click never skips a check that would come ticked. If the search itself fails and the app cannot tell whether there is an antivirus, the dialog says so and the button reads "Save unchecked", instead of acting as if there were simply none. A ClamAV that is installed but does not answer counts as no antivirus, though: the dialog shows the plain save button, as on a computer without one.
- **If the antivirus is suspicious, nothing is saved, and the person decides.** The app says what the antivirus found (with the threat's name, when it gives one) and offers "Save anyway", since it may be a false alarm; it deletes nothing on its own. The same goes when the file could not be checked (too large for the antivirus, or no answer): the app says so and offers "Save unchecked". An answer cut off midway counts as no answer, never as "clean", like a note torn off before the signature. If the person has already moved to another note (or opened the library, the trash or a canvas), or the file was removed on another device, when the answer arrives, the notice still shows. When the check was held back because it could send the file to Microsoft, the notice reminds that Defender's real-time protection follows the same settings, before the person chooses to save unchecked. Defender gives one answer for both "found something" and "could not finish", and the app says exactly that, without pretending to know which.
- **Nothing changes in sync.** This version talks to servers and devices on v0.9.64.

### v0.9.64: PDFs are now read in a room of their own

- **PDFs are now read in a room of their own.** To fill in an article's record, search its text, summarize it or make the clean copy, the app has to open the PDF up, and a PDF may be made to jam whoever reads it: a file that asks for endless memory or sends the reader spinning. Before, that happened inside the app itself, and the jam took the open notes down with it. Now each reading happens in a separate process the app opens just for that file and closes right after. Like a lab glovebox: the hazardous material stays inside, you handle it through the gloves, and if anything goes wrong it all stays behind the glass.
- **The room has a size and a clock.** On Linux, before it reads the file, that process limits itself: memory in line with the file's size, 30 seconds of processor time, no file written to disk, no new program started, and ordinary programs of the same user cannot peek into its memory (a program with the system's debugging privilege still can). On macOS the file and processor limits apply (the memory limit is asked for too, but not counted on: depending on the version, macOS may refuse it or not enforce it, and this has not been tested on a Mac yet). If the system refuses any of the other limits, the reader does not read the file, rather than read it without that limit. On every system, past 60 seconds the app ends it. If reading fails while importing a PDF, nothing is kept and the app asks you to try again, instead of keeping the file as if it had no DOI; in search, the PDF keeps the passages it had and is read again the next time the app opens. The same goes for a PDF carried over from before a change of keys: it waits for the next time the app opens, instead of being tried on every sync and holding the app for up to a minute each time.
- **On Linux, the room is also locked.** With the file received and before it starts reading, the process locks itself with two of the system's own locks. One (seccomp) leaves only the few operations it needs to read and answer; on a processor it does not know, the reader refuses to read. The other (Landlock) takes away all access to files, TCP network connections and reaching other programs where the kernel has it (other kinds of connection the first one already refuses): on an older kernel it holds in part or not at all, and the first one still holds. Even a PDF that found a flaw in the reader would have nothing to open, nowhere to send anything and nothing to run. On Windows, for now, only the separate room and the clock apply.
- **What comes out of the room is still taken as true.** The glovebox protects the app, but the app believes the answer that comes through the gloves: a mistake in the parser's logic, or a reader taken over by a flaw in it, could hand back a wrong record, wrong text or a "clean" copy that is not. The app's own code forbids unsafe Rust, but the outside libraries it uses to read the PDF (such as lopdf) are not under that rule, so the flaw could be in them, in the parser's logic or in the compiler. On Linux, the locks leave the reader nothing else to do meanwhile.
- **Nothing changes for whoever uses the app, nor in sync.** Records, search, summaries and the clean copy give the same results as before. This version talks to v0.9.63 servers and devices.

### v0.9.63: "Save copy" now gives a clean copy

- **"Save copy" now gives a clean copy.** Besides its pages, a PDF can carry things a PDF reader runs: scripts, actions run on opening, forms, links and even other files hidden inside it. The copy that goes to Downloads keeps every page of the article and leaves all of that out. Whoever needs the file exactly as it was kept ticks "Save the original file", and the app says what it may carry. Like getting a book without the inserts and hidden pockets: every page to read is still there.
- **A PDF that cannot be cleaned says so.** If the file is encrypted, damaged or too large to rewrite, the app says a clean copy cannot be made and saves it only as the original, if the person ticks that option.
- **The saved name loses program endings.** The name already could not hold folders, Windows reserved names or the character that turns text around, and it always ended in `.pdf`. Now a program ending hidden in the name goes too: `artigo.pdf.exe` becomes `artigo.pdf` and `leia-me.exe` becomes `leia-me.pdf`, so a known program ending does not hide behind `.pdf`; a repeated ending, or one disguised with a space or a forbidden character, goes too.
- **Nothing changes in sync.** This version talks to v0.9.62 servers and devices.

### v0.9.62: the server is not held up by a request that takes too long

- **The server is not held up by a request that takes too long.** Each message that reaches the sync server now has a maximum amount of work: 30 seconds reading and writing the database and checking signatures. A request made to tie the server up (one that forces a huge search, say) is cut off at that point and the connection is closed; the device connects again and carries on where it stopped. Time the server only spends waiting for the device to take what it sent does not count, and whoever asks to follow thousands of notes at once (a new device) has the time counted note by note. The cut never falls in the middle of a step already started, such as storing an edit and telling the other devices about it: that step finishes first. Like a chess clock: it runs while the server thinks, stops while it waits for the other side, and a move already started is played to the end.
- **Whoever stops reading is disconnected.** A device that stops taking what the server sends, for five minutes, is disconnected instead of tying up the server forever. A device that is only slow, but still receiving, is not affected.
- **An attachment announced past 100 MB is ignored by the device.** The app never keeps a file larger than 100 MB, and each file travels in 1 MB pieces. If the account's list of files says a larger file is coming, or one whose number of pieces does not match its size (which only a stolen or broken device would write), the device does not wait for that file, does not show it as arriving and keeps none of its pieces. So a made-up count of millions of pieces costs nothing.
- **Nothing changes in the protocol.** This version talks to v0.9.61 servers and devices.

### v0.9.61: the sync server still reads nothing it keeps, and that is now checked

- **The sync server still reads nothing it keeps, and that is now checked.** PDFs and notes reach the server encrypted, in pieces, and it only keeps and passes them on. A file made to attack whoever opens it (a malicious PDF, say) has nothing to attack on the server, because no program there opens a PDF, an image, an archive or an Office document. A test now breaks the app's build the day someone, by mistake, brings such a reader into the server, makes it write files to disk or adds an address that hands out a file in the browser. Like a post office with no letter opener at the counter: if nobody can open envelopes there, a poisoned letter harms none of the staff.
- **Nobody touches another account's things, not even by forging the address.** New tests have a stranger, someone who only reads and someone who edits try, with the id of another person's note, to delete it, swap its content, share it, take someone off it, publish a new key or send members a fake key. All of it is refused and the note stays as it was. They also prove that a reader cannot promote themselves, that nobody can take an invite out of someone else's inbox even knowing its number, that nobody can switch off another account's device, and that whoever keeps trying is disconnected at the fifth refusal.
- **Nothing changes for whoever uses the app.** The server already behaved this way; this version only locks it in with tests. It talks to v0.9.60 servers and devices.

### v0.9.60: a PDF still arriving shows on the note

- **A PDF still arriving shows on the note.** When another device attaches a PDF, it now shows at once in the note's row of attachments, dimmed, with how much has come ("Arriving… 40%"). Before, it only showed once it had arrived whole, and whoever opened the note did not know a file was on its way.
- **An upload that did not finish is said plainly.** If the device that sent the PDF stopped before finishing and the server emptied the upload after 30 days (v0.9.59), the note shows "Upload not finished", and hovering explains: the PDF arrives when that device connects again, if it still has the file. Like parcel tracking saying "returned to sender" instead of leaving you waiting at the window. The notice goes once the first piece sent after the emptying reaches this device, and the progress comes back. A screen reader is also told, once, when the upload stops and when it comes back, without reading out each piece.
- **Nothing changes on the server or in the protocol.** This version talks to v0.9.59 servers and devices.

### v0.9.59: interrupted uploads stop taking space for ever

- **Interrupted uploads no longer take space for ever.** When a device started sending a large file and never came back (lost, wiped, uninstalled), the pieces already sent stayed on the server, counting against the account until it was closed. Now the server keeps each new file as "on its way" until a device confirms it arrived whole, and empties what stayed on its way for 30 days with nobody touching it, giving the space back to the account. Like a parcel left at the post office counter: if nobody picks it up in time, it goes back and frees the shelf, but whoever holds the receipt can send it again.
- **Nothing is lost for it.** Each device confirms the file once all its pieces and the account's list of attachments are on the server, and a device that received the file confirms it too, so one of them coming back is enough. If the server emptied an upload, the device that still holds the file sends it all again on its next connection, by itself, and only confirms afterwards. An old confirmation, from before the server emptied it, does not count: the server asks for the upload again.
- **Files already sent stay as they are.** What went up before this version counts as confirmed and is never emptied.
- **Whoever hosts picks the time.** The `QN_ORPHAN_DAYS` variable changes the 30 days (`0` turns the clean-up off); the server checks once an hour.
- **Server and apps must update together.** The Sync protocol is now 13, because an older app could not confirm its files and the server would empty its uploads.
- **Limits.** A device that only follows an emptied file (without holding it whole) does not yet show that the upload was not finished: that comes in a coming version. If the sending device drops off in the instant between the last piece and the confirmation, and no other device receives the file within 30 days, the upload is emptied; when it comes back, it sends it again.

### v0.9.58: every account has its space on the server

- **Each account has a space ceiling on the Sync server.** Until now, one account could send as much as it liked and fill the server's disk, stalling everyone. Now the server counts, per account, how much it stores (5 GiB and a million items by default) and how much it sends a day (2 GiB), and turns down what would go past the ceiling. Like a building that gives each flat its own parking space: no one leaves the neighbour without a spot. Whoever hosts the server changes the ceilings with `QN_QUOTA_STORAGE_MIB`, `QN_QUOTA_ITEMS` and `QN_QUOTA_DAILY_MIB`, and the server warns in its log when the total stored passes `QN_STORAGE_ALERT_GIB` (50 GiB by default).
- **A full account is not silenced.** Small items (text edits, up to 64 KiB) get some room past the ceiling, so you can still delete things and write while you free space. The account index (the list of folders and notes) has room of its own for small changes (up to 256 MiB and 100,000 items in the index's own history), so deleting a note does not wait for space, even in an account that is already full. If even the index's history has no room left (an account from before this limit, with its index already over it), the app folds the index on the server into a single copy that already carries the deletion, and the note is deleted once that copy is stored. If even the fold does not fit (an index too large, or one that does not fit even folded), the note is deleted before the index change, since that is what frees the space; with the deletion goes a receipt sealed with your account's key, which the server keeps and hands to your other devices: those following the note drop it at once (a device still waiting for its key drops it when it next follows the note), even if the device that deleted it shuts down before sending the index change (the next device then sends it). One exception: a deletion already queued by an earlier version of the app still waits for the index change, as before, and goes only once space is freed another way. Think of a registry office keeping a certificate: any heir can show it, and no outsider can forge one, not even the server itself, which lacks the key. Key changes are never turned down for lack of space, so removing a member always takes effect.
- **The app tells you and waits, losing nothing.** When the server turns down a send for lack of space, the app tells you once, keeps what did not go up and tries again in 15 minutes, even if the connection drops and comes back meanwhile (if the device cannot store or read the pause, it may try once sooner; the server checks the quota again and turns it down if there is still no room). It tries sooner only when the server confirms that a note or a removed attachment in that full account was deleted: deleting text does not bring the retry forward, and a pause for the day's sending always waits its time. If it was a large attachment, only large items wait; text keeps going. Space is charged to each note's owner: if a note shared with you lives in a full account, changes to that owner's notes wait (not only that note's), and your own notes keep going up. A history clean-up turned down for lack of space stays owed and goes later by itself. The warning appears at most once an hour, even if the connection drops and comes back (if the device cannot read or save the time of the last warning, it may appear again on the next connection).
- **The sync window shows the space used.** A bar shows how much of your quota is taken, how many changes are kept and how much you sent today, with a warning when space or changes pass 90%.
- **Removed attachments leave the server.** Until now, removing a file from a note deleted only this device's copy: its encrypted pieces stayed on the server, taking space. Now the app asks the server to delete them. Limit: files removed on earlier versions stay on the server, and deleting their note does not remove them, because the app no longer knows they exist; they leave when the account is closed.
- **Server and apps must update together.** The Sync protocol is now 12, because an older app would not understand the "no space" answer and would stop syncing.

### v0.9.57: deleted text leaves old versions too

- **Text you deleted also disappears from old versions.** Every note and conversation keeps, encrypted, the history of every edit: it is what lets two devices' simultaneous edits merge. Until now a deleted sentence stayed in that history, and anyone holding the note's key (another device of yours, a member, someone invited later) could read it in old versions. Now the app rewrites the history with each deleted letter replaced by a blank of the same size. Like using correction fluid on a notebook's old pages without tearing them out: the page numbers stay the same, so it still fits with anyone's copy, but what was deleted can no longer be read.
- **When it happens.** On its own every 200 changes to a note (which also gives back the space the post-quantum signatures took), when a conversation forgets something, once for every note the first time you open the vault on this version, and when you choose "Forget earlier versions" in the note's sharing window.
- **It reaches the server and everyone with the note.** For your own notes, the clean history goes to the server, which deletes the old record and passes it on to your devices and to whoever received the note. Anyone still holding the text checks that the only difference is what the note no longer shows, takes only what they lack and cleans their copy too. The app only sends it once the server holds all your edits to that note and nothing from another device is left to read, so no edit is lost.
- **Server and apps must update together.** The Sync protocol is now 11, because an older app could not merge the clean history and would stop at every sync.
- **Limits.** A member cleans only their own copy: the history on the server is cleaned only by the note's owner. Until the next clean-up, someone invited can still read what was deleted since the previous one. The databases delete the old rows, but the (encrypted) space is only overwritten when the database reuses it. If the server turns down a note's cleaned history as too large, the app tells you, and the earlier versions stay there until a later clean-up fits. On a note shared with you, "Forget earlier versions" cleans only this device's copy, and the button's hint now says so.

### v0.9.56: the key changes again once a member's card arrives

- **Anyone who had not updated the app gets the new key as soon as they do.** When the owner changes a note's key (for example, when removing someone), the app does not wait for every member's post-quantum card: anyone without it gets the new key the classic way, so the removal takes effect at once. That left a gap: that key stayed on the server protected only by classic encryption. Now, as soon as that person's card arrives, the owner's app changes the key of the notes they are on, and the new key reaches them the hybrid way. Like changing the lock the moment someone leaves and, when the neighbour's new safe arrives, changing it again so their copy is kept inside it.
- **An editor with an old card gets the full pass on their own.** If an editor's card gains the post-quantum signing key, the notes they edit that require both signatures change key, and the new pass already carries that key. Until now, anyone without their card checked their edits with the classic signature only (the limit of v0.9.55); with the new pass, everyone checks both.
- **A limit that remains.** The keys the person received before their card stay protected the classic way only, so what was written before the change keeps that protection for them.

### v0.9.55: edits and editor passes get the second signature

- **Every edit on a shared note now goes out with both signatures.** Until now, whoever edited someone else's note signed the edit only with the classic signature (Ed25519). Now they also sign with the post-quantum one (ML-DSA-87), both over the same text. Think of a cheque signed in two different inks: forging one is not enough, because the bank checks both.
- **The editor pass got both signatures too.** The pass is the permission the note's owner gives to whoever may edit. The owner now signs it with both keys and, when they know the editor's post-quantum key, puts that key inside the pass and vouches for it. So whoever receives an edit knows which key to check the second signature with, even without ever having seen the editor's card.
- **Each note requires both from a marked point on.** A note created now requires them from the start. A note shared before this version moves to a new key at one of the owner's syncs, as soon as no other key change of it is on its way, and from that key on every edit needs both signatures. What was written before still holds with the classic signature, as it always did. The requirement applies only where the app already knows the owner's post-quantum key.
- **Anyone editing with an old pass waits a moment.** An editor who still holds only the classic pass keeps their edits on the device and sends them as soon as the new pass arrives, which the owner's app issues on its own at the key change. Nothing is lost.
- **Server and apps must be updated together.** The Sync protocol is now 10, because an older app would read the new edit as a bad signature and skip it. With the bigger pass, the hidden part of every invite is now at least 32 KB, and the server now accepts envelopes of up to 128 KB, so invites keep carrying the older keys of notes with many key changes.
- **The new signatures do not give away how much you wrote.** Each edit grew about 5 KB with the second signature. Left alone, that would push short edits into a finer range of sizes, and the server could again tell a 5-letter edit from a 150-letter one. The app now leaves the signatures out of the rounding, so short edits all keep the same size.
- **A limit that remains.** An editor whose post-quantum key nobody knows (no new card and no key in the pass) has their edits checked with the classic signature only. Their pass is still protected by both of the owner's signatures. It is the same rule key changes already follow for anyone without the new card.

### v0.9.54: the server requires the second signature

- **The server now requires the second signature to log in, remove a device and close an account.** Until now, the post-quantum signature (ML-DSA-87) was checked by the apps, between people; the server only looked at the classic one (Ed25519). Now, once the server receives your account's card with the ML-DSA key, it keeps that key for as long as the account stays open and asks for both signatures at three moments: on the certificate of each device that logs in, when a device is removed from the account, and when the old account is closed after a change of keys. Think of a building's doorman who, once your second ID is on file, no longer lets in anyone showing only the first, even a perfect copy.
- **The stored key never changes or disappears.** A card that later arrives without the ML-DSA key, or with another one, is refused, so nobody can "downgrade" your account to the old signature. If your account had sent its card before this version, the server stores the key at the first login from an updated app, as long as that card already carries the ML-DSA key (cards from v0.9.51 on do). A card from v0.9.50 or earlier lacks it: the key is stored only when the updated app sends its new card, right after logging in, and until then the server checks only the classic signature. While the account exists, the stored key never changes or disappears; only closing the account erases it.
- **Server and apps must be updated together.** The Sync protocol is now 9. An app on v0.9.53 or earlier does not connect to a v0.9.54 server, nor the other way round.
- **A caveat for anyone who changed their vault's keys on v0.9.53 or earlier and has not synced since.** The request to close the old account, kept on the device, was made without the new signature, and the old identity no longer exists to sign it. In most cases it still closes the old account, because the server only stores an account's ML-DSA key once an updated app logs into it. But if the server already holds that old account's key, it refuses the request. So you are not stuck, the app gives up closing the old account and syncs through the new one. The old account stays open on the server with what was stored in it before the change, always encrypted. The app says so on the Sync screen, and the notice stays there until you tap "Got it". If another of your devices is still on the old account, its Sync screen offers "Join with the new words".
- **A limit that remains.** The server stores the ML-DSA key the first time it sees it. Someone who had forged the classic signature before that could make the server store their key instead. It is the same trust on first use the apps already place in each person's card.

### v0.9.53: the change-of-address card gets the second signature

- **The change-of-address card now carries the second signature too.** When someone changes their vault's keys, the app sends their contacts a "change-of-address card": the old identity signs "my new identity is this one" and the new one signs the same line. Until now, only with the classic signature (Ed25519). Now each of the two also signs with the post-quantum one (ML-DSA-87). Anyone who already has the person's new card (with the ML-DSA key) requires that second signature: a change-of-address card without it moves no note. It is the same care v0.9.52 brought to invitations and key changes, now on the document most worth forging, because it is the one that says "follow this person somewhere else".
- **The list of who is on your notes keeps a single signature, on purpose.** That list travels locked in a safe only your own devices open, with a symmetric key, the kind quantum computers do not threaten. A second signature inside it would only add size, protecting against no one.
- **A caveat for anyone who changed their vault's keys on v0.9.51 or v0.9.52.** The change-of-address card made on those two versions lacks the new signature, and the old identity no longer exists to sign again. People who already had your new card will turn that move down. What to do depends on who owns the note:
  - **If you own it:** for those people the note stays on the old account. Ask them to first copy elsewhere anything they wrote in it offline that has not gone up yet, and then delete the old copy for good (from the trash too). Then you share the note again from your new identity, and it arrives for them as a new note.
  - **If you are on someone else's note:** the owner's app turns the move notice down. Send the owner your new share code: they take your old identity off the note and share it again with the new one. Nobody has to delete anything, and you keep reading your copy meanwhile.
  - **Anyone who changed keys before v0.9.51** is affected only if the move had not been accepted yet when the other side got your new card (with the ML-DSA key); the same steps fix it.
- **An accepted move cut halfway no longer hangs.** If the answer to a move notice was cut halfway and the card then stopped holding (for instance, for the reason above), the app takes back the part that never started and finishes only what had begun, instead of leaving a debt that blocked changing your own keys forever.
- **Every invitation got bigger.** With the new signatures, the change-of-address card grew from 1 KB to about 13 KB. So the server cannot tell by size which invitation carries a move (or which role it gives), the hidden part of every invitation is now at least 16 KB instead of 1 KB, so it has the same size in reader and editor invitations, with or without a move. The whole invitation still differs on one point the server already saw: a post-quantum invitation is larger than a classic one.
- **Whoever joins a note with many key changes reads all of it.** With a larger hidden part, an invitation has less room left for a note's old keys (in a test with 600 changes, 122 fit instead of 195). Without them, whoever joins might not read what was written under the keys left out, sometimes the whole text. Now, when an invitation to someone not yet on the note cannot carry them all, the app first folds the note's history on the server into a single snapshot, locked with the key the invitation hands over, and only then invites: the person reads the note as it is, with its history inside the snapshot. Someone already on the note whose invitation reached them holds the older keys, so a new invitation to them folds nothing; if the earlier invitation has not reached them yet, the new one folds the history all the same.
- **Nothing changes on your screen, and you do not need to update everything together.** The Sync protocol stays at 8; an older app ignores the new signatures and checks the old ones, as always.

### v0.9.52: the second signature is now required

- **The second signature is now required from anyone who has updated.** In v0.9.51 the app started writing a second signature, ML-DSA-87, on invitations and key changes, but still only checked the old one. Now it requires both: on an invitation, as soon as the app knows the sender's new key (from their card); on a note's key change, from the first key change of that note the device sees carrying both signatures (see below). Think of a notary who, once they start using a second, forgery-proof stamp, turns down any new deed that carries only the old one.
- **Each person's card is replaced by the full one, never the other way round.** People you already knew have their earlier card in your vault, without the new key. The app asks for their card again and, when the same card arrives with the new key, keeps that one instead. A server that later sends the card without the new key is ignored.
- **What was signed before the person updated still counts, with two caveats.** A note's older key changes are still accepted with the old signature alone. On each device, the two-signature rule starts with the first key change of that note it sees carrying both signatures (on the owner's device, with the first key change they make after updating); from there on, no key change from that version forward passes with the old one alone. A key change whose new signature was stripped before the device first saw it looks like one from before the update and passes with the old signature alone: that is the honest limit of this part.
- **Invitations from a device that has not updated.** An invitation someone sent before updating, still waiting in your inbox, is turned down if you already have their new card. One updated device of theirs is enough for their new card to reach you; if they resend from another device still on v0.9.50 or earlier, the invitation again goes out without the new signature and is turned down again. Ask them to update the device they send from before resending. Key changes are similar, but the threshold differs: a key change made from an owner's device that is still old is turned down by devices that have already seen a key change of that note carrying both signatures (including the owner's own devices that made one after updating); a device that has seen none yet accepts it with the old signature alone. To avoid refused key changes, update all your devices before changing who is on your notes.
- **Nothing changes on your screen, and you do not need to update everything together.** The Sync protocol stays at 8.

### v0.9.51: a second, future-proof signature

- **A second, future-proof signature on invitations and key changes.** Every invitation and every key change of a shared note was already signed by you (Ed25519), and that signature is what stops the server from forging an invitation in your name. A large quantum computer could one day imitate it. They now also carry a second signature, ML-DSA-87, from a family of mathematics that such a computer does not break. It is like signing the same page twice, in two different hands: a forger has to imitate both. If the first ever falls, the second gives the forgery away; if the new one has a flaw nobody knows yet, the old one still stands.
- **Your key card carries the new signing key.** The ML-DSA key is 2592 bytes, too long for the share code, so it goes on the same card as the post-quantum encryption key (v0.9.48), signed by your identity. Your share code and safety number do not change.
- **Nothing changes on your screen, and you do not need to update everything together.** The Sync protocol stays at 8: the old signature is exactly as it was and the new one goes in a separate field, which a v0.9.50 app simply ignores. For now the app only writes the second signature; the next step makes it require it from anyone who already has the new card, so stripping the new signature from an invitation stops being of any use.

### v0.9.50: the stored invitation no longer shows which note or role

- **The invitation stored on the server no longer says which note it is for or with what role.** Up to v0.9.49 an invitation's envelope carried on the outside the note id, the role (reader or editor), the time of the invitation, the editor's pass and, after an account key change, the notice linking your old identity to the new one. All of that now goes inside the encrypted part, which only the invited person opens. Think of a letter whose subject line moved from the outside of the envelope to the first line inside. A reader's envelope and an editor's also have the same size, so not even the size gives the role away.
- **A shared note's key change no longer says which note it is for either.** When you take someone off a note, the app changes its key and sends the server a notice with the new key for each member. That notice carried the note id outside; now it goes without it. Whoever receives it already knows which note it is for, since it arrives in that note's history, and checks the signature with the right id, so a notice the server moves to another note is refused.
- **What the server still knows, on purpose:** to enforce who reads and who edits, it still receives, in a separate request, which document was shared with which account and with what role. And next to each envelope waiting in the inbox until the person opens the app, the server notes who sent it, to whom, which document it refers to and when it arrived. What changes is what the envelope shows: the note id, the role, the time written by the app, the pass and the link between identities are no longer in view.
- **Update the Sync server and every device together.** The Sync protocol is now 8. A v0.9.49 app could not open a new invitation and would turn it down without a word, so it does not connect to a new server until it is updated. Older invitations already waiting in the inbox keep opening.

### v0.9.49: new invitations go out with both locks

- **New invitations go out with both locks.** In v0.9.48 each identity gained a post-quantum key (ML-KEM-1024) on a signed card. The Sync server now keeps that card: your app publishes yours and fetches the card of whoever you invite. A card only counts if its signature matches the share code you already have for that person, like receiving the key to a new padlock by mail, checked against the seal you already know. From then on every new invitation is closed by both locks (X25519 and ML-KEM-1024), so someone who copies the server today cannot open it even with a future quantum computer.
- **Each person's card is pinned in your vault.** The first card that checks is stored, encrypted, with the contact and never replaced. A dishonest server that later sends a different card is ignored.
- **Waiting invitations.** If the person has not opened the updated Quark Notes yet, they have no card on the server. Instead of sending the invitation with a single lock, the app keeps it and shows in the list of people with access: "Invite waiting for this person's key card; it goes out on its own once the card arrives". As soon as their card shows up (the app checks again every minute while connected, and on each new connection), the invitation goes out by itself. Removing the person or changing their role while it waits only changes the kept invitation, without changing the note's key.
- **Update the Sync server and every device together.** The Sync protocol is now 7. An old app does not connect to a new server (or the other way round), so anyone left on the previous version stops syncing until they update.
- **In key changes, people who already have a card get both locks.** When you remove someone from a note, the new key goes to each person who stays: with both locks if their card is pinned, and with the classic lock, as before, if they have not opened the updated app yet. Your own copy always gets both. Sharing again with someone already on the note, to change their role, also takes effect at once, the same way: they already hold the key, and waiting for a card would leave an editor editing until they update.
- **Still to come:** the note id, role and time of an invitation are still visible to the server next to the envelope; they move inside the encrypted part in the next step (8b2).

### v0.9.48: a second, future-proof lock for invitations

- **Your vault gained a second lock for invitations, built for the future.** When you share a note, its key travels in an envelope closed with your identity (X25519). Someone who copies those envelopes from the server today could try to open them many years from now with a large quantum computer. Each identity now also has an ML-KEM-1024 key, NIST's post-quantum standard, taken from the same master key (so your recovery phrase is still all you need). The new envelope is closed by both locks at once: opening it means breaking both, and they rest on different kinds of math. If one ever fails, the other still holds.
- **Your share code and safety number stay the same.** The new key is 1568 bytes, too long to paste in a message, so it travels on a card signed with your identity. The server only carries the card and cannot swap in one of its own without the signature failing.
- **For now, invitations still use a single lock.** This version prepares the identity and the envelope format. Invitations switch to both locks once the Sync server keeps the cards (the next part, which needs the server and every device updated together). Nothing changes in how you use the app, and the invitations you already have keep opening.
- **The plan gained deliverable 9 of phase 10:** also cleaning the edit history of notes and conversations, so deleted text does not linger even in old versions.

### v0.9.47: conversations with your notes forget what you deleted

- **Conversations with your notes forget what you deleted.** When you ask your notes, the conversation keeps each answer along with the titles of the notes it came from. Before, deleting a note for good left that title and that answer in the conversations, like a book's index that keeps citing a chapter already torn out. Now every answer drawn from that note loses its text and the note's title, and a notice says it cited a deleted note. Your questions stay as you wrote them, and the other notes the answer used are still there to open. This also holds for a note deleted on another of your devices, and the model no longer sees those answers when you carry on the conversation.
- **A forgotten memory also leaves the conversation where you asked for it.** When you say "remember that…", the assistant keeps the memory and the conversation keeps your request and the confirmation. Before, forgetting or editing the memory left the old words in that pair of messages. Now the pair leaves the conversation, here and on your other devices, and the rest of the conversation stays as it was. The conversation open in the window also updates when you come back from the memories screen.
- **Use v0.9.47 on every device.** Each device cleans its own conversations and sends the clean version to the others. A device on the previous version receives those conversations already clean, but does not clean on its own an answer it gave from the note before it learned the note was deleted.
- **What stays:** as with any note, the conversation's edit history, encrypted on the device and on the server, still holds the old text. Cleaning the notes' history is a separate step.

### v0.9.46: your account's index now forgets what you deleted

- **Your account's index now forgets what you deleted.** Quark Notes keeps an encrypted index of everything the account holds: notes, folders, attachments, covers and who each note was shared with. That index is a notebook where nothing is erased: to remove a folder it crosses out the line, but the name stays readable under the stroke, together with the erased note's key and the list of who received it. Now, when something leaves the index, the device paints over those lines right away: it keeps that a folder was there, but no longer its name. The same cleanup also forgets a field's old value once it changes (a folder's name before it was renamed, a note's previous key). That old value does not go at the moment of the change but at the next cleanup: after a removal, when the history reaches 200 changes, or the first time you open the vault with this version. A vault you already had is cleaned this way the first time you open it with v0.9.46, without waiting for the next time something is deleted.
- **The Sync server forgets too.** After the cleanup, the device waits until the server holds everything it sent, then sends a new, clean index to stand in for the whole notebook. The server drops the old notebook and passes the clean index to your other devices, which do the same cleanup. A device you link to the account afterwards downloads the clean index. If another device of yours wrote something this one hasn't read yet, it waits: cleaning first would erase the other device's change.
- **Changes made with Sync paused could be lost.** With Sync paused, the app sometimes counted queued changes as already sent, and they never reached the server when you switched Sync back on. Now only a vault that never had a server set up does that; paused, everything stays queued until Sync is back.
- **Update the server and every device together.** Server and app now speak version 6 of the protocol; a device on an older app does not connect to an updated server, and the other way round, until both are on the same version. That is what protects the older device: it cannot read the clean index and, if it received one, might no longer open the vault.
- **What stays:** the index still keeps the codes (ids) of notes, folders and people, and the names of the fields, as it always did. An index too large for one Sync message (rare) is cleaned on the device but not on the server.

### v0.9.45: erasing a note for good now erases it on the server too

- **Erasing a note for good now erases it on the Sync server too.** Before, the note left your devices, but the encrypted copies of it and its attachments stayed on the server, like letters torn up at home whose sealed copies stay in the bank vault. Now the device where you erase it asks the server to destroy the note's whole record and that of each attached file. First it sends the server the list of notes without that note, so a device of yours that was offline finds the removal there when it connects. If the connection drops halfway, it keeps the request and repeats it on the next connection; with Sync paused, it keeps it until you switch Sync back on. If you move to another server before the request goes, it waits for you to come back to the old one: the new server never gets a request that isn't its own.
- **An erased note does not come back.** If a laptop that was offline returns with edits to that note, the server refuses to make it again and the note leaves the laptop too. For this the server keeps only a tombstone: the document's code and its owner, both already pseudonyms, with nothing of the content.
- **Whoever received the shared note keeps the copy they had, read-only**, as when you remove someone from a note, even if their device was offline at the time. Only the owner erases on the server.
- **Update the server and every device together.** Server and app now speak version 5 of the protocol; a device on an older app does not connect to an updated server, and the other way round, until both are on the same version.
- **One part is still missing:** the history of the account's list of notes (the manifest, also encrypted) still keeps the erased note's name and key. That comes in the next delivery.
- **Invitations sent before this version stay on the server.** They don't say which note they belong to, so the server can't find them when the note is erased. They stay encrypted, as they always were, and whoever accepts one later sees that the note no longer exists.

### v0.9.44: a fuzzer now combs through data from other people and the server

- **A fuzzer now combs through data from other people and the server, learning from each try.** The v0.9.42 tests already tried thousands of damaged inputs, but blindly, like someone testing a thousand random keys. The new test is the locksmith who puts an ear to the lock: when an input makes the code take a new path, it keeps that input and varies from it, going deeper each time. It runs on Sync messages, encrypted data, signed edits, invitations and key changes; PDFs from outside are not covered yet. The first runs tried more than 15 million inputs, with no failure.
- **It runs by itself on GitHub:** one minute per reader on every change and ten minutes every Monday morning. It is a developer tool: it does not ship in the app and changes nothing for people who use it.

### v0.9.43: a screen shows what the server receives for each note

- **A screen shows what the server receives for each note.** In the editor, the eye button opens "What the server sees of this note": on the left, the note as you see it; on the right, what the Sync server would receive for it. It is like holding a sealed envelope next to the letter inside. The envelope is not a drawing: the app signs and encrypts a full copy of the note the same way every edit is, shows the bytes and throws them away; nothing is sent. You can see what goes in clear (the key version, a random number for the piece, the document's name on the server, which is a code, and the account, which is a pseudonym) and what goes sealed (the text and its signature). "Encrypt again" seals once more and every byte changes, at the same size.
- **The screen checks the envelope itself.** Three checks run on the real bytes: the envelope opens again with the note's key, it does not open with another key, and no word of the note shows in clear in what would go to the server. If one fails, the screen shows the alarm.
- **The screen warns you when the cloud AI is on.** Then AI tasks (ask, summarize, translate) send the text to Anthropic protected only by TLS, like any secure website, not by this envelope. The screen says so plainly and that you turn it off in Ask your notes. With Sync off, it tells you nothing leaves the device.

### v0.9.42: thousands of broken inputs against everything that comes from outside, and a check on the libraries

- **Tests now try thousands of damaged inputs on everything that arrives from outside.** Before, the attack tests tried known tricks one by one. Now everything the app opens from the server, the disk or another person (edits, the list of notes, PDFs, invitations, key changes, the vault header and Sync messages) goes through thousands of altered versions: a flipped bit, a cut, extra bytes. None may open and none may crash the app, like testing a lock not only with a locksmith's five picks but with thousands of almost-right keys.
- **These tests already found a real gap, fixed in this version.** When checking a key change, the app checked the owner's signature and who each envelope was for, but not the contents of each envelope. A dishonest server could alter one person's envelope and the other members accepted the key change; only that person refused it when opening. No fake key got in, but now any change is refused by everyone.
- **CI checks the libraries the app uses**, on every change and every Monday: known flaws, abandoned or withdrawn libraries, licences that do not suit a closed app, and libraries from outside the official registry. On the first run, the `sha2` hashing library was on a version its authors withdrew and went back to the previous, mature one.

### v0.9.41: the sync server no longer learns how long your notes and files are

- **The Sync server no longer knows how long what you write is.** Encryption already hid what each note says, but not its length: a sealed blob was exactly as long as its content. Now everything grows to one of a few sizes before it is sealed, like envelopes sold in only a few formats: up to 511 bytes everything becomes 512 (the last byte holds the end marker), so a one-letter edit and a short paragraph look the same; then 1, 2 and 4 KiB; above that, sizes that grow at most about 12%. This covers edits, whole note states, the list of notes and folders, and the titles inside invitations.
- **The exact size of PDFs is gone too.** A small PDF falls into a size band, and a PDF of several megabytes shows only how many pieces it has. Before, the size to the byte was enough to recognise a known public paper.
- **New notes, folders and files get random ids.** The old id carried the time the note was made, and it shows in an invitation. Existing notes keep their ids, which still show when they were made.
- **All your devices, and the people you share with, need to update together.** What v0.9.41 seals does not open in v0.9.40 or older. Padding applies to what is written from v0.9.41 on; what is already on the server keeps its old size until it is written again. Still visible on purpose: when each edit happens, how many notes and files there are, who shares with whom and how many pieces a file has. Padding costs some space: up to 512 bytes per small edit, at most about 12% on big notes, and up to 1 MiB more per PDF of several pieces. [docs/METADADOS.md](docs/METADADOS.md) has the details (in Portuguese).

### v0.9.40: every old function now says what it does

- **Every old function now has a comment that says what it does.** Nothing changes in the app for you: the screens, sync, the files written and what goes over the network are the same, because only comments went in. 584 old functions had no explanation, spread across the app (the commands the windows call, sync, keys, voice, search by meaning, "Ask your notes"), the windows, the local database, the bibliographic references and the sync server. Each one got one to three lines in plain words: what it gives back, when it fails and the reason for what is not obvious, written after reading the function. Six comments that had drifted away from the function or type they explain went back to the right place. Whoever works on the code finds the explanation right above each function, and the baseline went from 584 down to 0: from now on no function goes without a comment.

### v0.9.39: the rest of the repeated Rust code is gone

- **The rest of the repeated Rust code is gone.** Nothing changes in the app for you: the screens, sync, the files written and what goes over the network are the same. Pieces that were copied in the sync server (the closed-account check, the checks of the signatures that remove a device and close an account, the refusals of an edit sealed under the wrong key, the list of who listens to each account), in the sync client, in the bibliographic references (the date and the test parts of the PDFs), in the local database, in the boards and in the repeated test setups now live in one place, with a name and an explanation. The sync and core tests got a shared module with the test device, the test vault and the test PDF. When one of them needs to change, it changes once. Duplicated Rust code went from 2,827 down to 1,671 lines, and the baseline locked in the new number. A few repetitions stay on purpose: the local models of "Ask your notes", the search by meaning and voice (they live in different packages, and joining them would need a new package), the test PDF builders copied across packages, the start of the Postgres writes (joining it would mean passing the transaction through closures), the loop that relays traffic in the sync tests (one holds traffic back, the other records it), the error messages of the board and Mermaid readers (they look alike but are different lists) and short steps repeated inside one test, which reads more clearly whole.

### v0.9.38: the repeated code in the app's windows is gone

- **The repeated code in the app's windows is gone.** Nothing changes in the app for you: the screens, texts and buttons are the same. Pieces that were copied across the windows that hand a job to the model (translating, drawing a diagram, arranging a board, the text tools, filling a reference and summarizing a study) now live in one place: the number of the job under way, the "Stop" that reaches that job only, the notice that the model is loading and the progress bar. The same goes for the model status that refreshes every second (in "Ask your notes" and in "Voice"), for each model's frame and download bar, for the screens that recover the vault and link another computer, and for the repeated test setups. When one of them needs to change, it changes once. Duplicated app code went from 938 down to 297 lines in TSX and from 11 to 0 in TypeScript, and the baseline locked in the new numbers. A few repetitions stay on purpose: short steps repeated inside one test file, the status of the search by meaning (it does not drop a late answer the way the others do), and the top of the model rows in "Ask your notes" and "Voice", which show different fields.

### v0.9.37: the repeated code in the app and in the model tasks is gone

- **The repeated code in the app and in the model tasks is gone.** Nothing changes in the app for you. Pieces that were copied across the model's tasks (translating, drawing a diagram, arranging a board, the text tools, reading a PDF's reference and summarizing a study) now live in one place: the queue that lets one task at a time use the model, the check that the vault was not locked midway, and reading the reply with a size limit. The same goes for fetching the vault header when linking another computer, and for the repeated test setups. When one of them needs to change, it changes once. Duplicated Rust code went from 4,035 down to 2,827 lines, and the baseline locked in the new number. A few repetitions stay on purpose: test models and test PDF builders copied between different packages, and the ranking of the best search results in the core, where each one breaks ties its own way.

### v0.9.36: the repeated code in the core of the notes is gone

- **The repeated code in the core of the notes is gone.** Nothing changes in the app for you. Pieces that were copied in two or more places of the core (opening the vault with the password, changing the keys, attaching a PDF, sending file pieces to the server, sealing a share again) now live in one place, with a name and an explanation. When one of them needs to change, it changes once. Duplicated Rust code went from 4,741 down to 4,035 lines, and the baseline locked in the new number. One 7-line repetition stays on purpose: the two signatures of a note's members look alike but sign different records.

### v0.9.35: the code nobody used is gone

- **The code nobody used is gone.** Nothing changes in the app for you. A clean-up removed 13 old functions that nothing called, 4 requests from the app to the core that the screen no longer made (move a folder, replace a note's whole text, and add or remove one board shape at a time; the screen now uses the paths that send changes together) and the 4 app shortcuts that led to them. That is 180 fewer lines to read and maintain. The automatic check also got a new rule: it fails when a public Rust function nobody calls, an unused app shortcut or a request to the core that the screen never makes shows up. Anything left unused on purpose (a feature on the way) goes on a list with the reason written down. The list starts empty.

### v0.9.34: the board editor now has comments

- **The board editor now has comments.** Nothing changes in the app for you. This is the third part of the clean-up: the 177 functions without an explanation in the board editor (what keeps the shapes, draws them, answers the mouse and keyboard, undoes and redoes, turns Mermaid diagrams into shapes and talks to the page) now say, right above them, what they do. Old functions without a comment went from 774 down to 597, and the baseline locked in the new number. The other 597 come in the next parts.

### v0.9.33: the core of the notes now has comments

- **The core of the notes now has comments.** Nothing changes in the app for you. This is the second part of the clean-up: the 161 functions without an explanation in the core (what opens the vault, keeps and lists the notes, keeps the list that goes to your other devices, syncs, shares and builds the covers) now say, right above them, what they do. Old functions without a comment went from 935 down to 774, and the baseline locked in the new number.

### v0.9.32: the old encryption and encrypted-disk functions now have comments

- **The old encryption and encrypted-disk functions now have comments.** Nothing changes in the app for you. This is the first part of the clean-up promised in v0.9.31: the 105 functions without an explanation in the two most sensitive parts of the code (the one that encrypts notes, keys and the vault, and the one that keeps encrypted temporary copies on disk) now say, right above them, what they do and why. Whoever changes them later, person or agent, understands them first. Old functions without a comment went from 1,040 down to 935, and the baseline locked in the new number. The other 935 come in the next parts.

### v0.9.31: the code is now watched for repetition, waste and missing explanations

- **The code is now watched for repetition, waste and missing explanations.** Nothing changes in the app for you. On every change, the automatic check now also looks for repeated code (the same piece in two places), redundant or wasteful code (needless copies, detours that do nothing, parts nobody uses) and new functions without a comment saying what they do. Code like that works today, but over time it becomes a "monster" that is hard to maintain; catching it early is cheaper.
- **How the watch works.** What already exists got a baseline: today there are 5,696 repeated lines and 1,040 older functions without a comment. These numbers can only go down: a change that raises either one fails, and whoever removes repetition or comments older functions locks in the gain. New code is held to more: copying a piece that already exists, or adding a function without a comment, fails right away, even if the total stays under the baseline.
- **A first cleanup.** For the new rules to pass, about 330 spots in the code were adjusted without changing what the app does: copies of data that did not need to exist, repeated branches, text built in a slower way, 31 exported items nobody used from outside, and two dependencies nothing used (one in Rust, one in the app).
- **Known limits.** The 1,040 older functions without a comment will get them little by little, in changes of their own, one part of the code at a time, so each can be reviewed calmly. Today's repeated lines (mostly in tests) will also go gradually; the rule makes sure they do not grow. The comment check looks at functions; a hard-to-follow rule in the middle of a function still depends on the reviewer.

### v0.9.30: you can now change the master key in the app, and your other devices come along

- **You can now change the master key in the app.** A new button in the sidebar, "Change the master key", walks you through three steps: confirm your password, write down the 24 new words and type them back. Nothing changes until the last step; cancelling before that keeps the old words working. It is for when the old words may have leaked: the new keys do not come from them, and the app asks the sync server to close the old account once this device reaches it. Until the server confirms, the old account is still there; if the connection drops first, the app asks again on the next one. A device that has not joined the new keys yet, and a copy of the vault made before the change, still open with the old words, and whatever someone already saw or copied before the change is not protected again.
- **Your other devices come back with the new words and bring what only they had.** A computer that was off during the change finds the old account closed. It shows "Account closed" and opens a window asking for the 24 new words and its own password. Once in, it brings what only it had: edits not sent yet, new notes and attached PDFs. A note another device deleted on purpose stays deleted, and a PDF both had is not doubled. Wrong words or a wrong password change nothing. If the keys change again before the device has brought everything over, what was left goes along to the newest keys, and two different versions of the same article are both kept. What is left out (covers, how notes are organized, edits in notes others shared with you) is listed under known limits below.
- **The "a member changed keys" notice now has a screen.** When someone on one of your notes changes keys, the notice shows in "Shared with me", with their new safety number and the notes they are on. Accepting takes the old identity off those notes (with a new key) and shares them again with the new one; declining drops the notice. Accepting needs a connection, and a notice disputed by another can only be declined.
- **What a device brings over goes out right away.** After a device comes back with the new words, what only it had starts going out to your other devices right after each read from the server, instead of waiting one or more rounds of the 5-second sync timer; how long it takes to arrive depends on the connection. Edits made offline do the same: they go out as soon as the note has been read from the server.
- **Known limits.** Renames, folder moves and pins made only on the old device for notes that still exist are not brought over; their contents are. Note covers are not brought over either. Notes others shared with you wait for the owner to accept your notice and share them again; edits you made there and had not sent come along only if the owner shares the note with you again as an editor. On Windows, changing the master key and coming back with the new words do not work yet: there the app cannot yet confirm that the new file reached the disk, and it refuses rather than risk a vault that will not open after a power cut. That is part of the work of bringing the app to Windows. Both devices need v0.9.30 or newer. Linking a new device right after turning sync on can take a few seconds, since the words open the vault elsewhere only once the whole list of notes is on the server; if it says the server does not know the words, just try again.

### v0.9.29: fifth step toward changing the master key, notes others shared with you follow you too

- **Fifth step toward changing the master key: notes other people shared with you follow you too.** A vault holding notes shared by others can now change its keys. After the change, the app sends each owner of those notes a notice signed by your old identity and your new one, the same "change-of-address card" as the previous version, now the other way round. You keep reading your copy meanwhile.
- **The owner decides.** The notice reaches the owner as a separate request, not as an invite. When they accept, their app takes your old identity off the note (the note gets a new key, so whoever stole the old key reads nothing written from then on) and shares it again with your new identity, with the same role. You get that invite as a move from the owner you already know, accept it, and edits flow both ways again. The new contact keeps the name the owner gave you, but starts unverified.
- **The same care against a stolen key.** Two notices that move the same person to different identities are held until the owner turns down the wrong one; a notice whose signature does not hold, sent from an account other than the new identity's, or from someone on none of the owner's notes is dropped without changing anything.
- **The change waits for the notices.** While one of your notices has not reached the server yet, or the owner has not finished sharing a note again after accepting someone's notice, a new change of keys waits. A notice the server never takes (the owner's account may be closed) is given up after five connections.
- **No screen yet.** Neither the change nor the answer to a notice has a screen in the app yet; they come in part 3. Whoever gets the notice needs Quark Notes v0.9.29 or newer: an older app turns the notice down without changing anything, and the person who changed keys misses new edits on that note until the owner updates.

### v0.9.28: fourth step toward changing the master key, notes you share follow you to the new identity

- **Fourth step toward changing the master key: notes you share follow you to the new identity.** A vault that shares your notes with other people can now change its keys too. After the change, the app invites again, from the new account, everyone who was on your notes, with the same role (reader or editor) and the note's new key. Whoever was on your list stays on it, on your other devices too.
- **The invitation carries a change-of-address card.** Inside it goes a notice signed twice, by your old identity and by the new one, saying "my new identity is this one". The recipient's app checks both signatures and checks that the old identity really owns that note. In the inbox, the invitation shows as a move by the person already there, with the name they gave you; accepting it moves the note to the new account instead of making a copy, and edits flow again. The new contact keeps the name but starts unverified: comparing the new safety number in person is still what proves it was you.
- **Two moves that contradict each other wait.** Someone who stole your old key could sign a card sending your contacts to another identity. If two invitations move the same person to different places, neither is accepted until the recipient declines the wrong one; and once a move was followed, any other move for the same old identity is held. A card whose signature does not check out, from someone who does not own the note, or sent by anyone but the new identity, moves nothing.
- **The other person needs an up-to-date app.** To follow the move, they need Quark Notes v0.9.28 or later. An older app declines the invitation, because it does not come from the identity it knows, and they keep the note tied to the old account until they update and receive the invitation again.
- **Not yet for notes other people shared with you.** Telling the owners of those notes about your new identity is the next part (2c-2). Until then the change is still refused in that case, with a clear message, and also while an invitation is unanswered, a change to members is still on its way to the server, or a shared note's list of people has not yet been checked with the server on this device (connecting is enough).

### v0.9.27: third step toward changing the master key, a syncing vault moves to the new account

- **Third step toward changing the master key: a vault that syncs moves to the new account.** The key change now works for vaults that have synced too. The first connection after the change only closes the old account on the server, with a request the app signed before the change, while it still had the old identity at hand. The app then reconnects on its own, and that second connection logs in as the new account and sends everything there. Each of your notes gets a new key that only the new identity receives, and this device gets a new device key. The old phrase no longer links devices; the new one does.
- **Your other devices need to join again.** When the old account is closed, its other devices are disconnected and show that the account was closed. To keep syncing on them, link them again with the new phrase. The screen that guides you through this comes in part 3.
- **A cut in the middle still breaks nothing.** If the device shuts down after the change and before the new account is prepared, the next connection finishes preparing it before saying anything to the server. If the connection drops before the server confirms the close, the app tries again on the next one.
- **Not yet for vaults that share notes.** A vault that shares notes, received notes from someone, has a share on its way or an unanswered invitation still refuses the change, with a clear message: handing those shares over to the new identity is part 2c.
- **Changing server waits for the close.** Until the old account is closed on the current server, the app does not let you move to another server, because the close request would go to the wrong place; connecting once to the current server is enough. A second key change also waits for that close.
- **Attachments must finish downloading first.** If a PDF from another device has not fully reached this one yet, the change waits, with a clear message: closing the old account deletes what was still on the server, and the new account could not deliver that file.
- **A revoked device does not block the close.** If another device revoked this one while it was off, the close still works: the app logs in to the old account with a key made only for that, which no revocation knows.
- **A connection open during the change stops.** If the app is connected when the keys change, that connection stops instead of sending anything for the new account over the old account's connection, and the next one follows the right order: close first, then join the new account.
- **Files keep the key they already had.** A PDF does not change after it is added, so anyone holding the old key could already read it before the change, and changing its key would hide nothing. Its key is locked again under the new master key, and files added after the change get new keys.
- **The same PDF added on two devices at once stays in both places.** It is then listed twice, under two internal names, but each device keeps only one copy. When the keys change, and also when the vault moves to another server, both entries move to the new place, and this device sends again, from the copy it keeps, the pieces of the one it does not keep. A device that has only the other one can still open it, even after the first is deleted. Before, moving to another server left that second entry without its pieces on the new server.

### v0.9.26: second step toward changing the master key, the change on your own device

- **Second step toward changing the master key: the change on your own device.** The app can now replace a vault's whole key tree: a new master key, a new identity, a new recovery phrase, and the database key and every note's and file's key locked again. Your password stays the same. The change happens in two steps, so the new phrase is written down before anything depends on it: first the app checks your password and shows the new phrase; nothing has changed yet. Then you type the phrase back, which proves you wrote it down, and only then does the vault move to the new keys. From then on the old phrase opens nothing in this vault.
- **A power cut in the middle of the change does not break the vault.** The database is copied already under the new key, and the original stays untouched until the copy takes its place in a single step. If the device shuts down before that, the vault opens as it was and the change is dropped; if it shuts down right after, the next unlock finishes the change by itself, with your password, the new phrase or even the old one.
- **No screen yet, and only for vaults that have never synced.** This part lives in the app's core; the button comes in part 3. A vault that has synced has an account on the server tied to the old identity, and moving it to the new account is the next part (2b); until then the app refuses the change for those vaults with a clear message. After that comes 2c, which lets your contacts know and gives shared notes back.

### v0.9.25: first step toward changing the account's master key

- **First step toward changing your account's master key.** Today, if someone copies your master key, changing your password does not help: the password only locks the same key again. The chosen fix is a full change: a new master key, a new identity and a new recovery phrase, with your notes and shares moved to the new account. This version brings the first part, on the server: an old account can be closed for good, at a request signed by the account itself. The server disconnects all its devices, deletes what it held for the account (encrypted notes, headers, invitations waiting for it) and refuses it from then on. People who had a note shared by that account keep their copy, read-only, as after any removal, and what it had already sent to others stays with them. The change itself, in the app, comes in the next versions.
- **Update the server and all your devices together.** The server and the app now speak version 4 of the protocol; a device with an earlier version of the app does not connect to an updated server, and the other way round, until both are on the same version.
- **Someone invited back to a note always gets it again.** If you were removed from a shared note and invited back right after, your device sometimes left the note stuck: new edits did not arrive and a "not allowed" error showed up for no reason. Now the device follows the note again as soon as the invitation arrives, and an old refusal from the server no longer shows as an error.

### v0.9.24: readers can no longer write to a shared note, even with the server's help (finding 1 closed)

- **Someone who can only read a shared note can no longer write to it, even with the server's help.** Readers and editors get the same note key, so until now only the server kept a reader from writing. Now every edit is signed by whoever wrote it, and an editor's edit carries a "pass" signed by you, the note's owner, valid only for that note, that key and that person. Devices take an edit only if it comes from you or carries your pass; an edit with no signature, no pass, a pass made by someone else, or one tampered with on the way is left out, and the note keeps syncing. Changing someone's role gives the note a new key, so the pass of someone who became a reader stops working. Notes shared before this version move to a signed key the first time your device syncs them; what was written before stays readable as history. Each edit grows by about 130 bytes (about 260 for an editor's).
- **Update all your devices.** An earlier version of the app cannot read signed edits or the new key change; until it is updated, new edits to shared notes do not show up in it, and edits it sends to a note that is already signed are left out.
- **Limits that remain.** With a dishonest server, someone holding an old key of the note, from before the switch to the signed key, can still add an unsigned edit to that old part of the history, and a former editor can add an edit under an old key version for which they still hold a pass. An honest server refuses both, because it does not take edits sealed under a key older than the last key change.

### v0.9.23: people you invite after a key change read the whole note

- **People you invite after removing someone read the whole note.** When you removed someone from a shared note, the note changed key, and anyone you invited afterwards got only the new key: what was written before the change stayed unreadable to them. Now the invite also carries the older keys, each one locked inside the new key, and the person reads the whole history, as with any shared document. Someone who already had some of those keys (a person invited again) keeps the ones they had and gets only the missing ones. An invite whose older keys were tampered with on the way is refused whole, nothing is saved, and it stays open for a good invite. Anyone who had accepted an invite from an earlier version of the app gets the history back with the next invite: the app reads the note again from the start. One limit remains: for a note that changed key a few hundred times, the invite carries only the most recent keys, to fit the size the server accepts, and the oldest part of the history is left out.
- **Opening several vaults at once right at startup no longer fails.** In a CI test, a vault now and then would not open, saying the database encryption was not ready yet. The cause was a race inside the encrypted database library: the first time the app uses it, it gets ready in two steps, and a second opening that arrived between them found the encryption not yet started. Now the app waits once for the library to finish getting ready before the first opening, and only then opens vaults.

### v0.9.22: your share list travels between your devices (finding 15 closed)

- **People you invite show up on all your devices.** Before, the list of people with access to a shared note lived only on the device where you sent the invite. If another device changed the note's key (when removing someone, for example), the person invited on the first device did not get the new key and lost access without anyone noticing. Now every invite, removal and role change travels with the note, signed by you, and all your devices reach the same list. Two devices deciding at the same time do not erase each other's decision; if both change the same person's role at once, the narrower one (read only) wins. A decision without your signature is ignored. A role change shows up on your other devices only once the server has applied it, and it is sent again if the connection drops halfway. If a device changes the key without knowing about an invite made on another, it hands that person the new key itself as soon as it learns of the invite. One limit remains: removing someone needs a connection, but if the connection drops before the removal reaches the server, your other devices only get it when that device connects again; until then, a key change made on another device still includes that person, and once the removal arrives, the next key change leaves them out.

### v0.9.21: an encrypted scratch disk and finding 14 closed

- **Encrypted scratch disk in Rust.** A new piece, `qn-disco`, becomes the only place where the app may leave a file on disk for a while (a large export being assembled, a rendered page). Everything goes in encrypted, under a key that exists only in memory and dies when the vault closes: whatever is left on disk after a crash is noise, and the app tries to wipe the folder on closing and again on opening (only the vault's own leftovers); a file that will not go right away stays where it is, encrypted, and the next opening tries again. A copy you choose to save outside the vault, such as a PDF in Downloads, does not go through it: it leaves unencrypted, after a warning. Two windows open on the same vault each get their own session, and one never wipes the other's files. We tested it with attacks (a changed byte, a piece cut off, moved, swapped with another file's or replayed, a file claiming zero pieces, another session's file, plain and hard links and a pipe planted to make the app delete, overwrite or hang on files outside the folder, the folder swapped for a link after it was opened) and under load (2,000 files written and read by 8 threads at once; 64 MiB written in about 0.2 s). No attack got through.
- **Nothing in clear in the vault folder.** A new test writes a note, attaches a PDF, searches, writes to the scratch disk and then looks for the text in every file of the vault folder, with the vault open and then closed. It finds nothing.
- Finding 14 of the threat model is closed on four fronts. Memory: SQLCipher's memory security mode is now on and the database cache dropped to 512 KiB; on a 16 MiB vault, opening went from 34 to 47 ms, searching from 30 to 41 ms and saving on each keystroke from 26 to 36 ms, about 40% more and not noticeable in use. A memory attack test reads the process's own memory looking for the text and the key: after the vault closes, no copy; the key in text never shows up, even with the vault open. The limit that comes with how it works stays: with the vault open, the pages in use are decrypted in memory. Memory dumps: a crash of the app, or of a program it starts (the Quarkdown engine, the local model), no longer makes the system write a dump file with the key or the notes' text: the limit is zero and cannot be raised again, when the system accepts the change (if it refuses, the app logs a warning and this limit does not hold). One limit remains: when the system hands crashes to a collector program (systemd-coredump, apport), the collector decides what to keep. The app itself stays covered, because the system hands over nothing from a process marked as not dumpable, and the app marks itself so at start (if the system refuses, the app logs a warning and this protection does not hold); for the programs it starts, the choice is the collector's. Window without a profile: the app window no longer keeps browser cache, cookies or storage on disk. Unencrypted copy only with a warning: saving a copy of a PDF to Downloads now asks for confirmation and explains that it leaves the vault without encryption; the saved file can be read only by your user. Exporting references warns too. A board selection copied to the clipboard does not warn yet.
- The scratch disk never keeps the vault from opening: if the scratch folder cannot open, the vault opens anyway and only what needs the scratch disk says why, never falling back to files in clear.
- The warning before saving a copy of a PDF goes away when you switch notes, so the previous note's attachment is never saved by mistake.
- The vault header is now written all the way to disk before it replaces the previous one, so a power cut in the middle does not leave an empty header in its place.

### v0.9.20: a piece-by-piece review of the encryption

- Phase 10, third deliverable, first part: a piece-by-piece review of the encryption, written up in Portuguese in `docs/REVISAO-DAS-PRIMITIVAS.md`. We checked that no random number used in encryption ever repeats, that each encrypted text is tied to its note and key version, that the Argon2id protecting your password meets every current OWASP recommendation, and that key changes and signatures can never be mistaken for one another.
- When someone was removed from a shared note, an editor who was offline could, on reconnecting, send the edits made offline still under the old key, which the removed person knows. Now the device first reads the key changes that arrived while it was away and only then sends, already under the new key (finding 12 of the threat model). One limit remains: a dishonest server can still hide the key change or skip the checks described below.
- The remaining case, an editor who was online, is closed too: a key change could cross an edit already on its way, and that edit was stored under the old key. Now the server refuses any edit sealed under a key older than the note's latest key change and tells the device, which waits for the new key and sends the same edit again under it. And removing a member is sent only after the server has stored the key change; until the server confirms it, the removal is kept on the device and sent again on every connection, so no window is left between the two and nothing is lost if the network drops halfway. We tested it with a real server, under load (8 editors and 320 edits while the key changes 5 times) and with simulated attacks: a removed member, an editor trying to announce a key change, malformed key changes and a thousand old-key edits in a row. No old-key edit got in.
- We also closed the trick of an editor who is still a member sending an edit with an invented key version, higher than any key change, to leave the other devices stuck waiting for a key that would never come. Now, once the note has a stored key change, the server refuses versions that no key change announced (on a note whose key never changed the server has nothing to compare with, and the devices are the ones that block it), each device uses a new key only after the server has stored its key change, and a device that still receives such an edit skips it with a warning and keeps syncing. It is also no longer possible to share a note again while the server has not confirmed a removal from it (the removal would arrive later and undo the invitation), or to compact its history before the new key is stored. And if you have two devices, a removal made on one of them that reaches the server late no longer undoes a share the other device made afterwards: the removal carries the point in the history where the key changed, and the server only takes off people invited before that point. And the invitation from the other device no longer hands over an old key: it tells the server which key it carries, the server refuses it if the note already has a newer one, and the key goes out only after the server has granted access. If it is refused, the app asks you to share again once the note has synced.
- The automatic review of the PR found ten points in how two of your devices change a key, and we closed all of them before merging. The main one: if two of your devices changed a note's key at the same moment (for example, both removing someone), two different keys could be left for the same version, and one device would stop reading what the other writes. Now the server keeps a single key change per version; the device that arrives second drops its own, takes the other's and changes the key again on top of it, leaving the removed person out. An invitation or a key on its way that crosses a key change made on the other device no longer hands over an old key either: the server turns it back, and the app seals it again under the new key or, if the person was removed meanwhile, hands over nothing. Changing someone's role no longer lets back in a person who was just removed, and a refused invitation gives the person back the role they had. When you switch servers, the app announces the newest key there before sending any edit, so nothing goes out under the original key, which a removed person still knows. We tested it with a real server and two computers of the same person removing someone at the same time, over three rounds: the race happened every time, and both always ended on the same key, without the removed person.
- A second round of the review found three more cases, also closed before merging. If your two devices took different people off at the same time (one takes Carol off, the other Bia), the key change made again on top could hand the key back to the person the other device took off. Now, when a device reads a key change made on the other that left someone out, it takes that person off its own list too, with a notice, and makes no key change before reading it. If a switch to another server stopped halfway (the app closed, the disk filled up), the app could talk to the new server using what the old one had confirmed; now the switch starts over from the beginning before any talking. And an invitation turned back by a server that is behind waits and tries again on the next connection instead of being lost.
- A third round of the review found nine points, all closed before merging. The manifest, which carries note keys to your other devices, now carries a new key only after the server has stored its key change; before, a key not yet confirmed (and possibly about to be refused) already reached the other device. When you switch servers, if the new server refuses the announcement of the key a note already uses, the app no longer deletes that key, which its edits are sealed under. An invitation the server turned back because of a new key made on the other device is sealed again only after the app reads that key's key change, because it may have left the person out; new invitations wait the same way. An invitation still on its way during a server switch goes to the new server sealed under the key announced there, instead of being refused and lost. Two invitations in a row to the same person, both refused, no longer leave them on the list with the first one's role. On the server, the last possible key version no longer overflows, and a second sync server process on the same database is now refused at start-up, because the key checks rely on one process per database (running several, on several machines, waits until those checks move into the database). We also checked that someone who lost access to a note can no longer read it, and the test of two devices removing someone at the same time now forces the race in every round instead of depending on timing.
- A fourth round found four more points, also closed before merging. If you switched servers and back (or a switch resumed after the app closed) before the server confirmed the key's announcement, the app forgot that the key was already in use and, on a refusal, deleted the key its edits are sealed under; now the mark stays while the announcement waits in the queue. If a note's newest key had arrived through the manifest before the app read its key change, switching servers could hand that key to someone the change had left out, because the new server would never show the change; now, in that case, the app takes off the note everyone listed before that key, with invitations on their way to them, and tells you at the next connection to share again with whoever should keep it. On the server, if the database drops the connection that guarantees a single sync process and a second process takes over, the first can no longer write anything (each write checks who took over last) and shuts itself down. And we recorded, with a test, the limit of finding 15 described just below.
- A fifth round found three more points, also closed before merging. An invite on its way while removing someone else changed the key could be turned back (and the person taken off the list) when the key change reached the server first, including after switching servers; now the invite waits until that key change is stored (or loses to another device's) and goes sealed under the key that won. If you invited the same person twice in a row and only the first invite went through, they vanished from your list although they had access; now they keep the role the server gave them, even when the reply to the first invite was lost with the connection and another device changed the key before you reconnected (when the server turns an invite back, it now says what role the person holds). And a removal waiting to change the key again no longer stops syncing when an even newer key arrives before its key change.
- One point remains open, recorded as finding 15: a note's member list is kept on each device and does not travel between your devices. Someone invited on one device is left out of a key change made on the other and loses access to what is written afterwards, until invited again. Correcting what we said before, the risk does not depend on a dishonest server. While a removal made on one device has not yet reached the server, an honest server keeps delivering to the removed person everything written to the note, including a key change and later edits made by the other device, which still lists them. Your devices narrow this risk but do not close it entirely: none stores a key change without first having read the newest one in the log (when a device tries a key change that competes with one already stored, the server turns it back, and the device reads the winner and makes its change again on top of it), and anyone left out of it is taken off the list. A window remains. If the other device, which still lists the person, stores its key change before your removal reaches the server, the person receives that key and can read what is written under it until the key change made again on top, which leaves them out, is stored. The device where you made the removal writes nothing under that key in the meantime. The lasting fix (a member list signed by the owner, travelling in the manifest) comes in the next PR.
- **When updating:** the sync protocol is now version 3. The server and the app must be updated together; an old app cannot talk to a new server, nor the other way round.
- Several copies of keys were left behind in memory after use: the Argon2id output, the parsed recovery phrase, the local database key as text, and note, attachment and device keys midway through conversion. They are now all wiped right after use.
- A test now confirms that a new device, if the server hands it a header from before a password change, does not inherit the old password: when joining, it always seals the key with the new one (finding 13).
- The review opened one new low-severity finding: SQLite, underneath the encrypted database, leaves short copies in memory that it does not wipe. Wiping them would make the database three times slower, so the decision is recorded as open (finding 14).

### v0.9.19: an automatic check for anything in clear on the server

- The second deliverable of phase 10 is an automatic test that looks for leaks of what you write. On every code change, CI sets up two devices for one person and one for another, writes unique phrases into every kind of content (folder name, note title and text, accented text, canvas, PDF name and contents, AI conversation, memory, bibliographic reference, cover template, contact name, a shared note and the recipient's edit), syncs everything through a real server and records every byte on the network. It then searches for each phrase in the traffic, in the server's database and in the files of all three vaults. A single hit fails the change. The test covers those phrases and that scenario, not any text by any path, but it is the first time the "nothing in clear" promise is watched by CI.
- So that it is not a test that passes because it is blind, it checks that it can see: the server's name, which travels in clear on purpose, must be found, and every record of 64 bytes or more the server stores (encrypted contents, headers and keys) must show up in the decoded WebSocket traffic. Each account's identity, which the server stores as two public keys joined, counts when both halves show up. We also checked by hand that it fails when a phrase leaks onto the network, into a vault or into the database.
- The test runs against the in-memory server and against Postgres 18 and pgrust. Audio is not included because the app never stores it: voice is transcribed in memory, and what remains is the note text, which the test covers.

### v0.9.18: phase 10 begins with the threat model

- Phase 10, the encryption audit, has started. Its first deliverable is the threat model: a page that lists who could try to read your notes (the Sync server, whoever steals its database, whoever listens on the network, whoever steals the laptop switched off or uses it switched on, whoever receives a shared note, the cloud AI provider when you turn it on) and says, for each one, what they can and cannot see, pointing to the code behind each answer. The page is in Portuguese.
- The page lists thirteen findings. None lets the server read your content on its own; the ones that expose anything need a dishonest server working with someone who is or was a member of a note, or access to the unlocked device. The two most important: the reader role is enforced today by the server, not by the encryption; and "delete forever" does not yet delete the encrypted copies on the server. Each finding already names the phase 10 deliverable that will close it.
- Documentation only: no app code changed in this version.

### v0.9.17: the README becomes a showcase

- The README is now the project's showcase: it opens with what Quark Notes does and why it is different, shows each part of the app with screenshots (documents and covers, canvas, local AI, scientific library, sharing, security and languages) and ends with four commands to get started. It is about a quarter of its old size.
- The version notes that piled up in the README now live in the changelogs: this page in English, its Spanish and Chinese siblings, and the Portuguese CHANGELOG, which is the reference.
- The long parts of the README moved to their own pages, in the four languages: architecture, security, how to run, comparison with other apps and next steps.
- The comparison with other apps now says that Quark Notes' AI and voice already work on the device; it still said "planned" before. The summary under the table now also names Joplin, which the table already showed with encrypted sharing.
- The contributing guide, the pull request template and the bug form now ask for the entry in the CHANGELOG, not in the README.
- Documentation only: no app code changed in this version.

A short record of what was fixed or adjusted after each version, for
anyone who needs to know what changed without reading the pull requests. Every fix has a
test that fails without it.

### v0.9.16: phase 9 screenshots

**Adjustments**

- Four new screenshots in "The app in action", taken in the real app with the demo vault: a folder's library, the article record, the cover gallery and the template editor. They close phase 9 of the plan. The demo vault gained a Cardiology folder with six made-up articles, one of each study type, two with a PDF, plus icons and colors on the folders and a colored cover on the class note.
- In the library, the title column now takes the space left over, and the other columns a share of the width. Before, in a narrow window, the title was squeezed to a few letters per line. The table has a minimum width and scrolls sideways when the window is narrower.
- The library's "Study type" filter is now the same height as the fields beside it, with its name on top, like the others.
- In the cover gallery, the chosen template is marked with the app's selection color, the same as the open note in the list. Before, it was a blue that clashed with the theme.

**Fixed (local review before the PR)**

- The "Scientific with band" and "Colored note" templates cut off a long title: in the first, the colored band had a fixed height and the title ran out below it; in the second, the space above the title pushed its end off the page. Now the band grows with the title, and the space above it is smaller.
- When switching from one article to another, the article record repeated itself: each switch added one more "Article record" row above the text. The bug dated from v0.9.7 and only showed after opening several notes in a row.

### v0.9.15: note covers in Quarkdown (phase 9, item 6, first part)

**Changes**

- Each note can have a cover, drawn by the Quarkdown engine from the note's own data. An imported article gets the scientific cover right away (title, authors, journal, year, study type and the folder's color); a plain note has no cover until you pick one.
- The note list shows the cover thumbnail beside each note. Only the note that changed has its cover drawn again.
- The "Cover" button in the note's toolbar opens the gallery: Default, No cover and each template already drawn with the note's own data. Four templates come with the app (scientific, scientific with band, note and colored note).
- You can write your own template in Quarkdown, with a live preview and problems shown by line and column. The note's fields come in with `.read {titulo}`, `.read {autores}` and the others listed in the editor. Templates and each note's choice are kept in the encrypted vault and go to your other devices.
- The note's data comes in as plain text: a title with commands or HTML shows as written and never runs. The thumbnail also loads nothing from outside the app, not even an image from an address a template brings.
- Not yet: the cover as the first page of the exported PDF (it comes with the export in phase 11), the image on the plain-note cover and the folder icon on the scientific cover.
- Fixes from the review, before opening the PR: the scientific template did not draw (the colored band at the top had no content, and the engine refused it); the thumbnail now removes outside addresses instead of relying only on the window's block; and, in the editor, a problem's line and column were wrong while you kept typing before the next preview.

### v0.9.14: phases 15, 16 and 17 plan, for master's, PhD and paper writing

**Changes**

- The [maturity plan](docs/PLANO-DE-MATURIDADE.md) gained three academic phases, after phase 14. Phase 15 brings references and ABNT: citations in ABNT and in any CSL style, formatted on the device, a checker that flags a citation with no reference and a field the standard requires, reading the library of an installed Zotero, citing by typing a DOI or PMID, and a warning for retracted articles.
- Phase 16 covers reading and literature review: a PDF highlight becomes a note with its citation and a link back to the page, a matrix compares the studies with the passage behind each cell, systematic-review screening produces the PRISMA 2020 flow diagram, and highlights can become spaced-repetition cards.
- Phase 17 is writing: an ABNT thesis mode with cover, title page, table of contents and lists, PDF and DOCX output, a manuscript in chapters with word goals and versions, and the advisor's comments and tracked changes, end-to-end encrypted.
- The ABNT style available in CSL describes the 2002 standard, so the plan checks each reference type against NBR 6023:2018 and NBR 10520:2023. New libraries (`hayagriva` for citations, PDF.js for an in-app PDF reader and `fsrs` for spaced repetition) only come in with approval.
- The "Next steps" section now counts eighteen phases, 0 to 17, instead of fourteen.
- Fix from the CodeRabbit review on PR #46: the table at the start of the plan now says that phase 16 depends on phase 14 to open other people's PDFs in the reader.
- Documentation only: no app code changed in this version.

### v0.9.13: search inside the PDFs (phase 9, item 4, second part)

**Changes**

- With semantic search on, the app reads the text of each attached PDF once, in the background, after the notes, and keeps the passages in the encrypted vault with the page of each one. The semantic search window shows how many PDFs have been read.
- The search bar finds a note by what its PDF says, by word or by meaning, and says on which page ("in the PDF, p. 2"); when the note was found by the word, the word is highlighted in the passage.
- In the library table, the word filter also looks in the text of the PDFs. An article found that way shows the passage and its page under its title; one found only by meaning says "by meaning". The study type and year filters still apply.
- A PDF in the trash, or erased, leaves the search at once; it comes back when its note is restored. A PDF made only of pictures of text (a scan) has nothing to read, and a damaged file is skipped.
- Limits: up to 500 pages and 300 passages per PDF. Word search inside the PDFs also needs the model, because the text enters the index when the PDF is read.
- Fixes from the review, before the PR was opened: the search limit counts articles, not passages, so PDFs that repeat a common word no longer hide the others; the library filter stays exact, and what only means the same shows when no article has the words; "COVID-19", "IL-6" and other words with punctuation are now found, in notes too; and the brackets of citations and links no longer show as highlights.
- Fixes from CodeRabbit's review of PR #45: a hyphenated word ("follow-up") finds the PDF where it was broken across two lines; a word typed with its accent as a separate mark finds the accented word, in notes too.

### v0.9.12: library view (phase 9, item 4, first part)

**Changes**

- In the note list, "View as library" shows the articles of the chosen folder, and of the folders inside it, as a table in place of the editor: title, authors, year, journal, study type and PDFs. It also works for the notes outside any folder and for all notes. The folder column appears only when the articles come from more than one folder; the notes outside any folder count as one group.
- Click any column's name, the folder and PDFs included, to sort by it, and again to reverse. The filters look for words in the title, authors, journal and DOI (accents don't matter), by study type and by a range of years. Clicking a title opens the article.
- Semantic search inside the PDFs comes in the next version.
- Fixes from the review, before the PR was opened: an article in a subfolder now opens from the table; editing a note that isn't in the list no longer puts it there; and one folder's error no longer stays on screen while another loads.
- Fixes from Kody's and CodeRabbit's review of PR #44: a read that ends after the table closed is ignored; an invalid DOI no longer counts in the filter; the PDF count updates when a PDF arrives by sync or is added; and opening the already selected note from Ask closes the table.

### v0.9.11: structured summary of the article (phase 9, item 3)

**Changes**

- Below the article record, "Summarize from PDF" has the assistant's model read the start of the PDF (up to four pages, about 8,000 characters) and build a summary in the outline the kind of study calls for: PICOT for trials, PECO for observational studies, PIRD for diagnostic ones, SPIDER for qualitative ones, PCC for scoping reviews, and objective, method, results and conclusion for everything else. If the record has no kind of study yet, the model sorts it first and notes it on the record; you can also pick the outline.
- Each field shows the page and the passage it came from. The app checks the passage against the pages and, around it, the numbers (by value: 31.5 does not become 3.15), at least half of the words, and that the field says "not" where the article does; whatever does not check out is marked "not found", never made up.
- Any field can be corrected, line breaks included. A new reading in the same outline keeps what you corrected, even a correction made on another device before it synced; switching outlines starts over, and the app asks before discarding your corrections.
- Fixes from the review, before opening the PR: a number with its decimal mark in the wrong place (3.15 instead of 31.5) or a field that says the opposite of the article no longer gets through; summarizing again without picking an outline no longer switches outlines or wipes corrections; a correction made on another device is not lost; and a sync during the reading no longer discards the summary that arrived.

### v0.9.10: phase 14 plan, defending files uploaded to the cloud

**Changes**

- The [maturity plan](docs/PLANO-DE-MATURIDADE.md) gained phase 14, for a cloud version: an uploaded file cannot take over the server, reach the database, the secrets or the internal network, change the platform or be used to pull data out of it.
- The foundation is that the server never opens files: they arrive encrypted. The risk sits on the device that opens a file, where a booby-trapped file that takes over the device acts with that account's keys and permissions, including in shared notes where it is an editor; encryption does not stop that. So the phase brings per-account quotas, a container with no privileges and no way out to the internet, tests that try to read another account's files and, on the receiving device, PDF reading in a separate, isolated process, a clean copy and an optional local antivirus scan.
- Documentation only: no app code changed in this version.

### v0.9.9: reading the article with your own GROBID (phase 9, part H)

**Changes**

- If you run a GROBID server, enter its address under "GROBID server (optional)" when you open the article record. "Read with GROBID" then reads the PDF's first two pages and fills only the record's empty fields.
- Only a copy of those two pages is sent, without your annotations or the file's metadata, and GROBID is told not to ask Crossref on its own. A server on this computer needs no question; one on another machine gets the pages only after you confirm, for every reading, and only over https.
- What GROBID returns goes through the same filter as the model: only what the pages print is kept, and the DOI goes in only after you check it. The server's address stays on this device.
- Review fixes: the copy no longer carries anything drawn only on the pages left out (through shared resources or Type 3 font glyphs), drops associated files, XMP and private data from every object, and keeps the color profiles the pages sent need. When it cannot tell what the copy would carry, no copy is made and nothing is sent.

### v0.9.8: looking the DOI up in Crossref or OpenAlex, with your permission (phase 9, part G)

**Adjustments**

- With a DOI on the article record, "Look up online" finds the article in Crossref or OpenAlex and fills only the empty fields, now including volume, issue, pages and publisher.
- Before every lookup the record asks: it shows the DOI that will be sent, warns that the service learns which article you are reading, and lets you pick the service. Only the DOI is sent, with no e-mail or anything else from the note, and you are asked every time.
- If the record's DOI changes between the question and the click, nothing is sent. An answer about another DOI is dropped, and each failure (no internet, unknown DOI, the service asking for a pause) is explained without touching the record.
- Review fixes: the DOI is checked again right before writing, closing the panel during a lookup no longer leaves a stale note in the list, redirects share one time limit, and titles with "&#x03B2;" or "x<y" show correctly.

### v0.9.7: the article record filled from the PDF (phase 9, part F)

**Adjustments**

- An article note with a PDF shows the "Article record" above its text: title, authors, journal, year, DOI and study type. "Fill from the PDF" has the assistant's model read the first two pages and fill the empty fields.
- The model does not make things up: only what the pages print is kept, and the window says what was left out for that reason. The DOI the model finds only goes on the record after you check it, because it may belong to a cited article. What the record already has is never replaced, and the note's text is only rewritten if you have not touched it yet.
- With the cloud on, those two pages go to the cloud model, and the button says so first.
- The DOI printed in the PDF, shown when you add the file, now goes on the record with "Add to the record", once you have checked it is the article's.
- A DOI that does not look like one (such as "pending") counts as empty and can be filled; and sending the note to the trash while the model reads writes nothing to it.

### v0.9.6: PDFs on your other devices (phase 9, part E)

**Adjustments**

- A PDF attached to a note now shows up on your account's other devices, whole and checked, and removing it on one device removes it on the others. PDFs kept before this version go too.
- The server never sees the file's contents or its fingerprint: each PDF travels as encrypted pieces under a random name, and the fingerprint uses a key only your devices have, so no one can match your file against a known copy by it. The server still sees how many pieces there are, the size of each and when they go up; a PDF of a very distinctive size could be recognised that way.
- A file that arrives different from how it left is thrown away and you see a warning; the same PDF kept on both devices is not downloaded again.
- The PDFs on a shared note do not reach the people it was shared with yet.

**Bugs**

- The server could drop the connection at the same point every time a device had many large updates to catch up on: they all went in one message, larger than the limit. They now go in several messages that fit.

### v0.9.5: DOI from the text and the PDF reader's memory limit (phase 9, part D)

**Bugs**

- A PDF whose first pages printed only a cited article's DOI could be refused as a duplicate, if the vault already had the cited article's PDF, or keep the wrong DOI and then block the cited article's PDFs. Now a DOI printed in the text is never taken as the article's: only the DOI in the PDF's details recognises the article and is kept. The printed one shows in the message, for you to check and add to the record if it is the article's, but only when the PDF's details have no DOI and the first pages print a single DOI; when the PDF was already in the vault, it does not show.
- A PDF built on purpose could make the reader use memory past its limit, by keeping many streams' lengths inside compressed streams. That path is now measured before reading and gets a limit of its own, shared among those streams, only when together they would pass 64 MiB; an ordinary PDF, even with many lengths kept apart, reads as before, and the measuring never takes more than a few passes over the file.
- A text with tens of thousands of different DOIs is read in one pass, and the search in the first pages finishes the page where it finds the second DOI and reads no other.

### v0.9.4: fewer icons, picked by hand (phase 9, part C)

**Adjustments**

- The folder icon picker now shows a short, hand-picked list grouped by theme (folders and files, marks, people, health, study, work, tech, art, home and travel, nature), instead of the four whole sets. That's 664 icons instead of about 10 thousand, and the icon drawings the app carries drop from about 5.5 MB to 0.6 MB.
- A folder that used an icon that left the list isn't left blank: it shows the usual folder icon, in the color you chose.
- A test checks that every name on the list really exists in its set, so a typo can't turn into a blank icon.

### v0.9.3: article PDFs in the vault (phase 9, part D)

**Adjustments**

- Each folder's menu gained "Add PDF…", and the note's bar gained "Attach PDF". The app reads the DOI and the article's details inside the PDF itself (its metadata or, failing that, the text of the first two pages) and puts the file on the reference note the vault already has for that article, or makes a new note from those details. The same file, or the same article, is never kept twice: the app says where it already is.
- Each PDF is encrypted in the vault with a key of its own, stored wrapped by the master key, in 1 MB pieces that can't be reordered or cut without the app noticing. On opening, the file is checked; a damaged attachment is refused, never handed over.
- The note shows its PDFs in a row above the text, with the size, "Save a copy to Downloads" and "Remove" (with confirmation). The limit is 100 MB per file, checked before the file is read.
- A malformed or hostile PDF doesn't crash the app: reading has size limits and any failure becomes "no details".
- For now the PDFs stay on this device only; taking them to the vault's other devices is the next part, without the server learning which file it is.
- Review fixes, before opening the PR: a saved copy always ends in ".pdf", whatever the original name, and a name without letters or digits becomes "artigo.pdf"; a note shared read-only neither gains nor loses PDFs; a badly encoded file name is refused instead of read halfway; the name loses the invisible marks that can make one file look like another; and when the PDF is already on a note in the trash, the app says so and "Open note" goes to the trash.
- PR review fixes: a PDF made of many pieces that each expand a lot has one memory ceiling for the whole file, encrypted or not; a DOI found in the text is used only when the first pages print just one, since a second is usually a cited article's; titles with "<" written as text and metadata in single quotes are read correctly; "Family, Given and Family, Given" becomes two authors; the PDF list holds every row while one is being saved or removed and reports nothing once closed; when the PDF could not be kept and the note made for it could not go to the trash, the app names the note that was left and offers to open it; and a damaged PDF asks to be removed before it is attached again.

### v0.9.2: folder icons and colors (phase 9, part C)

**Changes**

- Each folder's menu has a new "Icon and color…". There are about 10,000 icons from four open sets (Tabler, Phosphor, Lucide and Healthicons, the last made for health care), all working offline. Search by the icon's English name ("heart", "book") or by one of 12 themes (health, study, science, work and more), and filter by set.
- The color comes from a palette of 11, each with one shade for the light theme and one for the dark, all checked for contrast against the sidebar; or from any color you like, with a warning when it would hardly show in the sidebar. "Back to default" removes both.
- The icon and color are kept with the folder and reach the vault's other devices. A device with an older version of the app does not erase them when it changes the folder.
- The icons are checked when the app is built: only plain drawing shapes get in, never scripts, links or images. The sets' credits and licenses are in [`docs/AVISOS-DE-TERCEIROS.md`](docs/AVISOS-DE-TERCEIROS.md), and each license's text ships with the icons inside the app.
- Fixes from the review, before the PR was opened: if one icon set fails to open, the dialog keeps saying the others are still loading; and a color name that is not in the palette is never taken for one of its colors.
- Fix from the PR review: when the record that carries folders to the other devices cannot save a change (a new folder, a name, a place, an icon or a color), the change is undone on this device too. Before, this device kept it and the others never got it.
- Two more fixes from the PR review: while the icon and color are being saved, the choice is locked, so what is saved is what the dialog shows; and a folder whose icon set did not open the first time shows its icon as soon as the set opens, without closing and reopening the sidebar.

### v0.9.1: importing and exporting references (phase 9, part B)

**Changes**

- Each folder's menu now has "Import references…" and "Export references…". Pick a file exported from Zotero, Mendeley or EndNote (BibTeX, RIS or CSL-JSON) and each article becomes a note in the folder, with its record kept apart from the text; what the vault already has is left out, and the app says how many were skipped. To export, pick the format and use "Copy" or "Save to Downloads"; a file with the same name is never overwritten.
- One import takes up to 2000 references and 20 MB at a time. A larger file is refused before it is read, and a file saved in an encoding other than UTF-8 is refused with a request to export it again in UTF-8, so accents do not come in garbled.
- Fixes from the review, before the PR was opened: a line break in a title or abstract no longer makes a fake heading or a list in the note, and a dot in the middle of a title (".csv") is not read as a command; if an import fails partway, the notes it had already made go to the trash; a new citation key does not repeat that of a reference in the trash; a CSL-JSON file saved by Windows Notepad is read; a file name that is too long or reserved on Windows (such as "CON") is adjusted, and a failed write leaves no half-written file.
- Fix from the PR review: a "Copy" still waiting on the clipboard when the dialog was closed no longer shows "Copied" or an error the next time it opens.
- More fixes from the PR review: a CSL-JSON citation key is the one the export uses, and it stays unique in the vault; if some notes cannot go to the trash when an import fails, the error says how many were left; a RIS file with a long header before the first TY is recognized; an escaped dot (`\.csv`) shows in the note excerpt; while "Copy" waits, neither the format nor "Save" can change; and "COM0", "COM¹", "LPT³" and "CONOUT$" also get a prefix in the file name.
- Third round of the PR review: a RIS file with a header line that looks like a tag ("UK - based database") before the first TY is recognized; an id BibTeX cannot read ("a 1") gets a new key that does not repeat another folder's; and if some notes cannot go to the trash, the dialog lists all of them, each with a button to open it; after one is opened, the others stay listed in the dialog until they go to the trash.

### v0.9.0: reference library (phase 9, part A)

**Adjustments**

- Start of phase 9, the Scientific tab: a new module reads and writes references in the three formats that Zotero, Mendeley and EndNote export (BibTeX, RIS and CSL-JSON). Accents written the LaTeX way (`{\'e}`) become plain letters, and months, editors, pages and keywords move from one format to another without getting lost. There is no import button in the interface yet; that comes in the next parts.
- The same article is not added twice: the app spots the duplicate by its DOI or, without a DOI, by title, year and first author; a reference with neither a title nor a DOI is never taken for another. A DOI is found inside running text and always written the same way, whether it comes as `https://doi.org/...`, `doi:` or just the number.
- Each reference gets a citation key in the pattern reference managers use (surname, year and first word of the title, like `silva2024memoria`), with `a`, `b`, `c` at the end when two match. A key already in the list is never taken by a new one.
- Round trips: CSL-JSON keeps everything, and BibTeX and RIS keep what they have a field for; a type they do not know goes out as the nearest one (a magazine article becomes an article). CSL-JSON keeps the exact type (newspaper article, encyclopedia entry, blog post), name particles and suffixes ("de Gaulle", "King Jr.") and the date as written; BibTeX keeps note, edition, series, chapter, access date, PMID, master's theses, capitalized acronyms (`{DNA}`) and abstract paragraphs; RIS accepts the messy files websites export (a stray header, `ER -`, several ISSNs, a wrapped line). An invalid month never breaks an export, and a file with accents nested too deep does not freeze the app.
- A date that is not a date ("in press") and the day of a full date come back as they were, in all three formats. RIS recognizes patents, software, maps, videos and other types, joins several notes into one and no longer mistakes an abstract line starting like "CT - guided" for a field. Initials without dots ("Silva, J R") are no longer read as a suffix, and a stray `\{` in an abstract does not spoil the rest of the file.
- Third review, before merging: a chain of `@string`s that doubles at each step stops with an error instead of filling the memory; a `\{` in a name no longer joins two authors; `day` completes a date that already has a month, in RIS too; a master's thesis with its own type ("Dissertação") stays a master's thesis; the CSL citation key becomes the BibTeX key; a reference with nothing but a key no longer vanishes on export; an access date written as text comes back; keywords holding both `;` and `,` survive, and a brace with no pair ("alpha{; beta") no longer splits a keyword in two in CSL-JSON, without touching backslashes another program wrote (`\\server\share`); a DOI such as "N/A" no longer merges different articles and `%2F` in a link no longer hides the DOI; RIS reads `TY-JOUR` with no space, reports a file with no record in it, keeps the page when only the last one is given, writes the edition on one line, writes "in press" back in the year and marks an organization with a comma in its name ("Johnson & Johnson, Inc.,") the way EndNote does; each name's CSL options (fixed order, comma before the suffix) stay with the right name.
- All of it is written in Rust, with no new dependency; the JavaScript library the plan expected is no longer needed.

### v0.8.0: opening gate

**Adjustments**

- Phase 8 of the plan: [`docs/PORTAO-DE-ABERTURA.md`](docs/PORTAO-DE-ABERTURA.md) (in Portuguese) says, for each criterion before opening the project, whether it already holds, what the proof is and what is missing. Today 4 of 7 hold: security, languages, the local AI guide and licenses. Still missing: 30 days of sync on the VPS, measurements on three computers and the decision on the app's license, which is the maintainer's.
- New license list in [`docs/LICENCAS.md`](docs/LICENCAS.md): the models the app downloads (Qwen3 under Apache-2.0; multilingual-e5-small, Whisper and Silero under MIT), the programs built into the installer and every dependency. The gate now fails if a dependency comes in with a strong copyleft license, an unknown license or none, if a new model comes in without a reviewed license, or if the list goes stale.
- `CONTRIBUTING.md` gained a step-by-step for local AI in development mode: building llama-server, where a test vault's models live and how to run the tests with the real models, including the 50-question evaluation with no network.

### v0.7.5: phase 7 screenshots

**Adjustments**

- Four new screenshots in "The app in action", taken in the real app: pasting a Mermaid flowchart, the diagram on the board, **Arrange** and the text assistant. They close phase 7 of the plan.
- A board's name in the note list now comes from its topmost text (the title), not from the text added last. Before, pasting a diagram replaced the board's name with an arrow label. Boards saved before this version get the right name (and the right search text) once, when the vault opens, without moving in the list.
- A new diagram no longer lands on top of what is already drawn: if the middle of the screen is taken, it goes right below, aligned to the left, and the view moves to it.
- In a Mermaid diagram, an arrow that goes back to an earlier step (like "ajustar" from Revisar to Rascunho) goes around the boxes, and each label sits beside its arrow with no line crossing it. The same holds for the labelled arrow that **Arrange** creates. With several arrows going back over the same steps, each new lane runs outside the previous one's label, and a label too long to fit between the lines is broken into two or three lines.
- The blue outline that marks the focused button in side-by-side options (like Summarize / Task list / Write a passage) showed as a clipped sliver; it is now whole, inside the rounded border.

### v0.7.4: the cloud with your own key, only if you turn it on

**Adjustments**

- Phase 7 of the plan, last part: **Ask your notes → Models** has a new section, **Cloud, with your own key**. You paste an Anthropic API key and, if you want, turn on **Answer from the cloud**. Questions, translation, diagrams, the text assistant and the board's **Arrange** are then answered by the `claude-opus-5-5` model in the cloud, billed to your Anthropic account. Without a key, or with the key saved and the cloud off, everything stays on your computer, as before.
- Only what each feature already sent the local model leaves the computer: the question and the note passages picked for it, the text to translate or rewrite, the list of shapes on the board. It goes over an encrypted connection (HTTPS), straight to Anthropic, with no account name and no other notes. Search by meaning stays on the device.
- The key is kept encrypted in this device's vault, like the sync key: it goes away with the vault's password and does not go to your other devices. The window never reads it back, and **Forget the key** erases the key and turns the cloud off at once. A key pasted with spaces or a line break is accepted; anything that does not start with `sk-ant-` is turned down right away, and the old key stays.
- When Anthropic says no, the window says why in plain words: key turned down, no credit, key not allowed, too many requests, service busy, no connection, or the model chose not to answer. A reply cut off on the way is treated as a failure, not as an answer.
- Requests go with Anthropic's fallback on: if the main model declines a request under Anthropic's safety rules, another Anthropic model may answer instead, on the same account.
- No new dependency: the cloud uses the same HTTP client that already downloaded the models. The tests talk to a fake server on the computer itself; nothing reaches Anthropic while they run.
- The phase 13 plan now says plainly that an encrypted short link hides its destination from the server only if the server delivers the page that opens the link unaltered; the choice of defense (a page with a checked hash, opening it in the app itself, or another) is left to the shortener's PR. The README's plan section also counts fourteen phases, 0 to 13, instead of eleven.
- The cloud panel no longer goes back to an old state when a late read arrives after a newer change (for example, showing the kept key right after you asked to forget it), and touches nothing if the window closes in the middle of a change.

### v0.7.3: phase 13 plan, everyday tools

**Adjustments**

- The [maturity plan](docs/PLANO-DE-MATURIDADE.md) gained phase 13: daily planning tabs (a planner with the day's grid, tasks with repeats and projects, and a pomodoro linked to tasks) and two small tools, a QR code generator that runs on the device and a link shortener that can be encrypted so the server does not know where the link leads.
- The idea comes from OpenTodo, an open source task manager under the AGPL license. Since Quark Notes is proprietary, the rule is clean room: we take only which features exist and how each one is used, written in our own words and built from scratch in Rust and the app's Material 3, without copying any line of code, text, icon or screen.
- Documentation only: no app code changed in this version.

### v0.7.2: arrange the board with a request

**Adjustments**

- Phase 7 of the plan, third part: the **Arrange** button (the mosaic icon on the infinite board toolbar) takes a request in words, such as "connect collection to analysis and align everything left", and the same Qwen3 model as **Ask your notes**, on this computer, turns it into actions: connect two shapes with an arrow (with or without a label), align shapes on an edge or a center, space them evenly, and add boxes, ellipses or diamonds.
- The request covers the shapes you picked or, with nothing picked, all of them; the window says which. Arrows, lines, freehand strokes and locked shapes are left out, and a box with its label counts as one shape.
- The model does not touch the board. It sees only a numbered list of the shapes (the kind and the words of each) and writes a few lines of actions; the board itself checks every line against that list before anything changes. If a line does not work, the app asks once more with the reason; if the second answer does not work either, the window says the model could not turn the request into actions, and nothing changes.
- It all lands in one step: one Ctrl+Z takes every action back, and the change stays in the history and syncs encrypted like any edit. Arrows are drawn last, onto the shapes in their new places. If a listed shape is deleted or locked while the model thinks (say, by someone else's edit), nothing is applied and the window asks you to try again.
- The model still does one thing at a time, and **Stop** ends the request; whatever arrives after Stop is dropped.
- The local review before sending fixed two points: three window phrases had names the translation library would read as plurals; and a selection of only arrows showed "covers the 0 picked shapes" instead of saying that nothing there can be arranged.
- The PR review fixed a few more points before merging. A model answer cut off for length is no longer used halfway: the app asks again. A mistyped action at the end of the answer no longer vanishes quietly; the whole answer is refused. Text typed by double-clicking a box now sticks to it (they move together and count as one shape). If a listed shape gains or loses an element while the model thinks, nothing is applied. Distributing shapes too wide for the space sets them side by side instead of overlapping, arrows between very close shapes no longer point backwards, and shapes that did not move are not written to the history again.
- The second batch of PR review fixed two more points. An action line typed wrong with a full stop or exclamation mark at the end (such as `MOVE 2.`), or a short one with a word after the number (such as `move 2 right`), also makes the reply be turned down, instead of vanishing. And a model reply that arrives just after you lock the vault is dropped, instead of landing on the board.

### v0.7.1: a writing assistant in the editor

**Adjustments**

- Phase 7 of the plan, second part: the **Assistant** button (the wand on the text editor toolbar) runs three tools on the same Qwen3 model as **Ask your notes**, on this computer: **Summarize** the note in a few points, build a **Task list** of the actions it asks for, and **Write a passage** from a request of yours of up to 400 characters.
- The model hands back a draft, and nothing changes until you choose where it goes. **Insert into note** places the text after the cursor's line, with blank lines around it and never inside a code or formula block; it is an edit like any other, so one Ctrl+Z takes it all out and the change syncs encrypted. **New note** creates a note in the same folder, with a title that says where it came from and a last line saying the local model wrote it; the original stays as it is.
- The draft is checked before it appears: the task list keeps only list lines, all in the form `- [ ] task`, without repeats and at most 20; a summary or passage with no words is asked for again once, with the reason; a code or formula block the model left open is closed, so it cannot swallow the rest of the note. If the note asks for no action, the window says so instead of making tasks up.
- In a note you may only read (shared with you as a reader), the draft can become a new note but cannot go into the note.
- The model still does one thing at a time, and **Stop** ends the draft; whatever arrives after Stop is dropped.
- The local review before sending fixed four things: a draft the model ran out of room for loses its last line, which could be half written; the note's text can no longer pass itself off as your request; a draft never lands in the middle of a table, a quote, a list item or a block opened inside them; and a note in the trash gets no draft.
- The PR's automatic review found one more thing, fixed before merging: a click on **Assistant** or **Translate note** made while the last edit was still on its way to the vault acted on another note if you switched notes at that moment. That click is now dropped.

### v0.7.0: a diagram on the canvas from a note

**Adjustments**

- Phase 7 of the plan, first part: the **Diagram** button (the tree icon on the infinite canvas toolbar) puts a flowchart on the canvas as ordinary shapes, arrows and text. Each piece can then be moved, recolored and deleted like anything drawn by hand.
- The diagram comes from a text note, sketched by the same Qwen3 model as **Ask your notes**, on your own computer, or from pasted Mermaid text (`flowchart` or `graph`), which works with no model at all.
- The model does not draw. It writes a few lines of Mermaid, and the canvas's own reader checks them before any shape goes in. If the answer does not work, the app asks once more and says why. If the second one does not work either, the dialog says so and adds nothing to the canvas, instead of making up a drawing.
- The whole diagram goes in as a single step: one Ctrl+Z removes it all. The shapes go in the same way as any edit, so they are in the history and sync encrypted. The source note does not change.
- The reader turns down, with the line of the problem when there is one, text that is not a flowchart, a line it cannot read, a label that is too long and a diagram too big to read (more than 60 boxes or 120 arrows).
- Only the start of a long note is read (6,000 characters), and the notice at the end says so.
- The model still does one thing at a time: while it draws, a question or a translation is turned down with the reason, and the other way round. **Stop** interrupts the sketch, and leaving the canvas midway stops it too.
- Before sending, a local review fixed eight points: an arrow that goes back (like the example's "no") or skips rows now goes around the boxes on the side, instead of crossing another box or lying on top of the forward arrow; `--text-->` with no spaces is read as a label; pasted text inside a ```mermaid fence or with a `---` settings block on top is accepted; a box with an empty label shows its own name; a stray `end` is pointed out as an error; **Stop** pressed right after **Draw**, or when the model had already finished, no longer puts the diagram on the board; a board busy with another edit says so and keeps the text; and the model gets twice the room to answer, so a larger flowchart is not cut off.
- The automatic review of the pull request found more points, all fixed before merging: the model's larger reply budget did not reach the server in the app (only in the tests); a **Stop** kept for a sketch was lost when another job came in first; three backticks inside a label cut the block short; a fence of four backticks or of tildes closes only on the same mark; a subgraph with no `end` (a reply cut off midway) is refused with the line that opened it; an arrow to a subgraph is refused, instead of becoming a lone box with its name; the `;` inside a flag label (`A>yes; no]`) stays in the label; a box with no label whose name is longer than 120 characters is refused; two identical arrows between neighbouring boxes, or two loops on the same box, no longer lie on top of each other; a diagram too big even for the farthest zoom opens at its start, not its middle; a shape dropped with Esc mid-stroke is undone at once and does not ride along with the diagram's Ctrl+Z; and the cut-note notice stays when the diagram goes in on the second try.
- Known limits: flowcharts only, not the other Mermaid types (sequence, class, charts); subgraph frames and styles are ignored, and an arrow to a subgraph is refused; the layout is in layers, in the direction the text asks for.

### v0.6.3: fixes from the translation review

**Bugs**

- A code block opened right after a list item's mark (`- ~~~rust`) was not recognised: the code went to the model, the closing fence was read as an opening one, and the text after the block was left untranslated. Now the block belongs to the item and ends with it.
- A mark the model wrote another way (`⟦01⟧` instead of `⟦1⟧`) passed the check and could turn a link inside out. Now only the exact mark counts.
- A reply with only the protected parts and no words was accepted, and the line's text disappeared. Now it is refused, asked again and, if needed, the line stays in the original and is counted in the notice.
- In a table, the model could move a cell's code into another cell while keeping the bars in place. Now each cell has to come back with its own protected parts; spaces and words inside it may change.
- A line with tens of thousands of `[` and no `]` made translation very slow (16 seconds to prepare one line). Now it is read only a few times.
- The test for joining Chinese pieces tested nothing: the test model sent the text back unchanged and the translation fell back to the original. Now each piece comes back different and the test checks the exact join, with no space.
- If you switched folders while the list reloaded after a translation, the old list could cover the new folder. Now the list only shows if the place is still the same. Coming from a search, the notice only says the new note is open after the list of all notes has loaded.
- The translate dialog's **Stop** could, in a moment right after the translation ended, cancel a new question asked in **Ask your notes**. Now it stops only the translation it started.

### v0.6.2: phase 6 screenshots

**Adjustments**

- Three new screenshots in "The app in action", taken in the real app: choosing the language at sign-in, the whole app in Simplified Chinese, and the translate note dialog. They close phase 6 of the plan.

### v0.6.1: note translation on the device

**Adjustments**

- Phase 6 of the plan, second part: the **Translate note** button (the translate icon in a text note's top bar) writes the note in Portuguese, English, Spanish or Simplified Chinese with the same Qwen3 model as **Ask your notes**. No new engine, no extra download, and nothing leaves the computer.
- The translation is a new note in the same folder, and its last line says which note it came from. The original stays as it was.
- Quarkdown formatting is kept: headings, lists, tasks, quotes and tables keep their marks, and formulas, code, function calls (`.function {…}`) and link addresses never reach the model, so they come back exactly as they were.
- The app checks every reply from the model before using it. If a line comes back missing a protected part, or with lines added or lost, it asks again, then line by line. A line that comes back unchanged, untranslated, is asked again on its own, with a word that it was not translated. A line that still does not come back right stays in its original language, and the closing notice says how many did. If no line works, no new note is made.
- The window shows the progress (part 1 of 3, for example) and has a **Stop** button. The model does one thing at a time: a request made while it translates or answers is refused, not queued, and the message says why. Send it again once the job finishes or after you stop it.
- If the translate window leaves the screen mid-work, the translation stops, because nobody could follow or stop it any more. And if you pick another note while the list reloads with the new translation, your pick stays.
- Review fixes: `$$$` display formulas and spaced formulas (`$ x $`) also stay out of the text sent; a code block inside a quote stays as it is; a block at the margin ends a list item's body; the model can no longer lose a link's brackets, empty a link, or move a mark or a table bar from one line to another; a call in braces (`{.text …}`) stays whole; a line that already has the ⟦ ⟧ signs stays in its language and counts in the notice; a note of code alone is turned down before the model loads; a code block left open is closed before the footer; a **Stop** that comes after the last reply but before the save makes no note; and what you just typed is saved before the translation starts.
- CI translates a note with every kind of formatting using the real model (Qwen3 1.7B), checks that nothing protected changed and that the text really came out in English, in Spanish and in Chinese.
- Fix found by CI with the real model: told in English to write Chinese, Qwen3 1.7B sent almost the whole note back in Portuguese, untranslated (7 of 9 lines). The instruction for Chinese is now written in Chinese, and the note comes out translated; English and Spanish keep the English instruction, which already worked. The model also dropped the space next to table bars (`|收缩压 |120 |`); now each cell comes back with the spaces it had. And the closing notice says lines "came back unchanged from the original", because a word that is the same in both languages (like "Valor" in Spanish) also comes back unchanged.
- Fixes from the local review, done before sending to CI: ```npm i``` at the start of a line is inline code, not the start of a code block; an address with brackets (`…/Foo_(bar)`) stays whole; `+ [X]` counts as a done task; `a<b e c>d` is text, not an HTML tag; a line like `.NET is a platform` or `[Note]: take the medicine` is translated, because only a call alone on its line or a real link reference stays as it is; a note with no title is named "Untitled" in the footer, in the new language; the window shows "part 1 of 3" from the start, not "part 0"; the notice only says the new note is open when it was opened, otherwise it says the note is in the list; a tag with a bare attribute, like `<details open>`, stays protected; a chained call (`.sum {1} {2}::multiply {3}`) stays whole; a footnote (`[^note]`) keeps its name and only its text is translated; and if saving the new note fails, sync is still told.
- Known limits: infinite canvas notes are not translated, only text notes. The link to the original is by name, on the last line, because the app does not have links between notes yet.

### v0.6.0: the app in four languages

**Changes**

- Phase 6 of the plan, first part: the whole interface now exists in Portuguese, English, Spanish and Simplified Chinese. The **Language** button, at the top of the sidebar and on the vault screen, switches the language at once, without a restart, and the app remembers the choice. On first launch it follows the system language, and falls back to English when the system uses a language it does not have yet.
- Dates, numbers and plurals follow the chosen language ("1 note", "2 notes").
- Messages that come from the Rust core (password, sync, model and microphone errors) now leave as codes, and the window puts them into words in the interface language. That way Rust does not need to know any language, and a new language is just a file of phrases.
- The phrases live in JSON files in the i18next format (`apps/desktop/src/i18n/locales`), which translation platforms such as Weblate read without conversion. The plan asked for the `react-i18next` library; it was left out, because a small module of the app itself does the same without a new dependency.
- A CI check (`pnpm lint`) fails when a phrase shows in the interface without a key, when a language has one key fewer than the others, or when Rust uses a message code without a phrase.
- Known limits: the technical detail of some internal errors (a library's text, for example) stays in English inside the translated sentence. Weblate and LibreTranslate suggestions wait for the VPS step at the end of the plan. Note translation with the local model arrived in v0.6.1.

**Fixes before merging** (PR review)

- The security check blocked the language kept in the browser's storage, which sits in plain text on disk. The Rust core now keeps the choice, in a small file in the vault folder.
- After several wrong passwords, the wait notice showed as a code (`errors:too_many_attempts_minutes`) instead of the sentence. The number of minutes went as text, so the window could not pick between "1 minute" and "2 minutes".
- An error on the vault screen stayed in the old language when the language was switched right there; it now follows the switch.
- "Remember that …" showed the bare fact for a moment, without "I'll remember that:", until the reply finished arriving.
- A model download that failed because of the connection or the disk showed as "Internal error"; it now says it was the connection or the disk. An unknown sharing role shows which value was refused.
- The translation check also catches text in `label={open ? "Close" : "Open"}`, in `{ label: "Save" }` and in more attributes, and checks the board tools' keys one by one.
- The translation check let an unused phrase through when it merely started like a built key (such as `ask:model_…`); now the whole key must match, start and end.
- The note list built two date formatters for every note on every redraw; it now builds two per language and reuses them.
- If reading the saved language hung at launch, the window stayed blank; it now opens within 0.3 s, and the saved language applies when it arrives (unless you already picked another).
- Two quick language switches could reach the disk out of order and leave the wrong language saved; each choice now carries an order number that does not depend on the clock, and the app writes a choice only if it is newer than the last one written, one at a time, so a late write never lands over your latest choice, and a write that fails halfway leaves no half-written file behind.
- Pieces of an old question's answer that still arrived after closing and reopening the ask dialog were taken in by the new conversation; they are now dropped.

### v0.5.0: the assistant remembers

**Changes**

- Phase 5 of the plan: **Pergunte às notas** (Ask your notes) is now a conversation. Closing the app and opening it again picks up the last conversation where it stopped, and a question like "and the exam?" is understood from what came before. **Nova conversa** (New conversation) starts another, and **Conversas** (Conversations) lists the kept ones, with the option to delete.
- Write "Remember that I prefer short answers" and the assistant keeps it without calling the model. Under **Lembranças** (Memories) you can see, add, edit and forget each one. It follows memories as preferences but never cites them as a source: the facts still come only from your notes.
- Conversations and memories live in the vault, encrypted, and sync like any note, but they do not show in the note list or in search, and cannot be shared.
- Forgetting is for real: the memory leaves the database (which overwrites the deleted space) and your other devices. Editing replaces it with a new memory, so the old sentence does not stay in the new one's history.
- The plan asked for the `rig-memory` library; it was left out, because the vault already stores, encrypts and syncs, and one more dependency would only repeat that.
- Known limits: the Sync server keeps the old encrypted copies, which it cannot read, until there is a "delete on the server" (phase 10). The manifest history also keeps the old memory's key, protected by your account key, so whoever has the account key and those copies can still read the old sentence. Older versions of the app show conversations and memories as text notes, so update every device.

**Fixes before merging** (PR review)

- Editing a memory that failed midway erased the original. Now the new one is written first, and the old one leaves only after.
- Forgetting a memory that failed to tell the other devices left it alive on them, with no way to retry here. Now the notice goes first, and a failure leaves the memory in place to try again.
- A memory or conversation that a device on an older version synced as a note turns back into a memory or conversation after updating, and leaves the note list, search and index.
- A question is never kept without its answer: both are written together, and an answer that is too long is cut at the vault's limit.
- "Remember that …" no longer writes into the vault opened after a lock that came in the middle.
- **Conversas** and **Lembranças** open even without a downloaded model, to read and delete what is already kept.
- A conversation that finished loading after **Nova conversa** no longer takes the new one's place. On reopening, a conversation deleted on another device leaves the screen.
- In **Lembranças**, a list read before a change no longer hides what was just saved, and a failure to forget keeps the question open to try again.
- Without a model, a kept conversation also opens for reading, and removing the chosen model on the models screen no longer hides **Conversas** and **Lembranças**. Deleting a conversation while it was still loading no longer brings it back.
- A conversation that failed to save no longer shows messages that were not kept. A memory whose forgetting failed and was forgotten on the second try now stays gone after the vault is reopened. This holds even when rereading the saved state also fails the first time. A memory an older version kept as a note turns back into a memory when the vault opens, without waiting for another change. A memory edit that had already reached the other devices and then failed to wipe the old one no longer erases the new one. An edit or conversation already saved is no longer reported as failed when only the internal tidying after it fails.
- Editing a memory now swaps the old one for the new one at once: a failure midway never leaves both in the list, and an old copy left over is gone after the vault is reopened. A new note that did not reach the other devices is undone instead of staying on this one only. Two devices chatting at once before syncing keep both exchanges, each question next to its answer.
- If the conversation cannot be saved, the answer and the saved memory still stand and the screen says the exchange was not kept in the conversation (before, trying again saved the memory twice). An old conversation list no longer brings back a deleted conversation, a late answer no longer switches the open conversation, and a conversation deleted on another device leaves the screen when the answer starts a new one. In **Lembranças**, a change that fails still shows the list.
- A new conversation only shows in the list (and reaches the other devices) once the question and the answer are kept, so a failure never leaves an empty conversation behind, and a conversation that was kept is not reported as lost just because rereading the list failed.
- A question such as "Lembra que dia é a consulta?" goes to the model and is no longer saved as a memory. An answer that could not be kept in the conversation stays marked that way when it moves up into the history. If saving a change and rereading the saved state both fail, the screen keeps showing the state from before, and an edit that failed this way no longer makes the memory disappear.

### v0.4.3: new README screenshots

**Changes**

- The screenshots in this README were retaken with the new Material Web interface.

**Bugs**

These turned up while the screenshots were being taken.

- The chosen note in the list was a strong blue, and the time and the start of the text were hard to read on it. The chosen row now gets a soft tint of the brand color, with text in its usual color. The same goes for chosen options in button groups and in tabs.
- The "Quark Notes" title in the sidebar broke onto two lines, squeezed by the tool buttons. The tools now sit on their own line, just under the title.
- With a long note open, the sidebar footer, with "Synced" and the Trash, slipped below the bottom of the window. The three columns now always stay inside the window, and only the note scrolls.
- In Contacts and devices, after choosing Devices, the tab marker stayed on Contacts. It now follows the open tab.
- The read-only note notice used the red of errors. It now uses the indigo of informational notices.

### v0.4.2: Material Web, part 2

**Adjustments**

- Phase 12 of the plan is done: MUI and Emotion are out of the project. Short notices, hover tips, alerts and the invite counter are now the app's own components, drawn with Material 3 colors and shapes, and the screens' layout uses plain CSS on those same tokens.
- The app is a little lighter to download: counting compressed JavaScript and CSS together, the bundle went from 517.9 kB to 510.4 kB.
- Hover tips also show when keyboard focus reaches the control and close with Esc; a short notice waits while the mouse or focus is on it.

**Bugs**

- Two tests faked the note's rendering without the styles field the app expects. In CI, when the fake answer arrived before the test ended, the preview broke. The tests now send the full answer.
- A contact's name no longer disappears when it is typed the moment the contact list opens.
- The notice at the bottom of the window no longer goes away while keyboard focus is on it, and no longer stays stuck open after it is shown again.
- Button tips are now read by screen readers too, such as the explanation of "Compact history".

### v0.4.1: Material Web, part 1

**Adjustments**

- Phase 12 of the plan, first part: the app's buttons, fields, windows, menus, lists, switches and tabs are now the official Material 3 components (Material Web), replacing MUI's. Light and dark colors come from the Material 3 rules, and icons are built into the app, with nothing downloaded.
- Short notices, hover tips and the layout still use MUI; they change in part two, which also removes MUI from the project.

**Bugs**

- Screen readers now announce tabs as tabs, count list items, call the editor "Texto da nota" and the drawing board "Quadro". Before, some of these elements had no name or role.
- The microphone and the drawing tools no longer look switched on when the action didn't happen (for example, when there is no voice model yet).
- Enter in a one-line field sends its form again, as before the switch: unlocking the vault, creating it, renaming and changing the password. With the submit button off, Enter does nothing, and Enter on the show-password button only shows the password.
- A switch, select, tab or filter that the app turns down goes back to the right state at once, instead of showing the option that was turned down.
- The **Functions** panel puts the cursor in its search box from the very first opening, and picking a function leaves the cursor in the text, not on the button.
- Folders with subfolders open and close from the keyboard: right arrow opens, left arrow closes, and screen readers say whether the folder is open.

### v0.4.0: ask your notes

**Adjustments**

- Phase 4 of the plan: the **Pergunte às notas** (Ask your notes) button, in the sidebar, answers questions with what is in your notes, and each part of the answer carries a number, such as [1], that opens the note it came from. When the notes do not hold the answer, it says so instead of making one up.
- The answer comes from a language model running on this computer (Qwen3, Apache-2.0 license), through llama.cpp's llama-server (MIT), which ships with the app. The first time, the dialog measures the computer's memory, recommends one of three models (Minimum, Light and Full, from 1.8 GB to 5 GB) and downloads the chosen one from a pinned commit, checking its SHA-256 before use.
- The model never roams the vault: the app first picks up to six passages (about 3,000 tokens), merging the word search and the meaning search, and only those passages reach the model, together with your memories and the latest exchanges of the open conversation. Notes in the trash never get in, and one long note cannot take more than three places.
- The model's server opens no network port at all: it answers on a Unix socket, inside a folder made fresh on every run that only your user can open (0700). Before the first question, the app checks with the operating system that whoever answers there is the very process it started, and every call requires a new password on every run, kept only in memory (`zeroize`). For now, because of this, the feature runs on Linux and macOS. It starts with the first question and leaves after 10 minutes without use, or as soon as the vault is locked, taking with it the passages it still held in memory.
- The answer shows up as it is written and can be interrupted with **Parar** (Stop). Below it sit the passages that were read, each leading to its note.
- For now, the llama-server that ships with the app uses only the processor. The version that uses the graphics card (Vulkan) comes later as an optional download.
- New CI: a job builds llama-server, downloads the Minimum model and asks 50 questions about 25 sample notes inside a network namespace with no internet. It passes if the right note is cited in at least 80% of them, which also shows that nothing needed to leave the machine.
- Review fixes: the app checks that whoever answers on the server's Unix socket is its own llama-server (it must repeat a random name given at startup), not another program in its place; locking the vault in the middle of an answer cuts the answer off at once; closing the window stops the question; a note edited after indexing is not quoted from its old text; a download that stops sending data gives up after 60 seconds instead of hanging; a link like `[1](https://…)` is not turned into a citation; a model that could not be deleted from disk stays chosen; and the model file is checked against its SHA-256 before it is loaded.
- The three models are now pinned to a commit and a SHA-256, and CI checks the downloaded file. In the December 1, 2026 evaluation, the Minimum model cited the right note in 47 of 50 questions (94%).
- llama-server is built with the processor instructions listed one by one (AVX2, FMA, F16C, BMI2), and the app warns before trying when the processor lacks them, instead of crashing with "illegal instruction".
- Second review round: a question asked the moment the vault locks no longer runs after it is unlocked; the final reply sent back to the window carries only the citation numbers (the text and passages arrive as events, which locking cuts off); the model file is checked against its SHA-256 before every server start; and locking the vault kills the model process at once, even mid-answer. Locking while the model is still loading kills the process too. Cancelling a download now always wins, even when it lands together with an error, the end of the file or the last step, and the read left behind ends by itself within 60 seconds.
- Third review round: a citation mark with an invalid part, such as `[0-3]` or `[1,3-2]`, stays as plain text in the window as a whole, matching what the app uses for the source list; removing a model while another is being chosen no longer erases the new choice; the error from a start that was thrown away (vault locked, model changed) no longer sticks in the window; and the script that builds llama-server refuses to delete a folder given through `LLAMA_SRC` outside the `target/` folder, so it never takes someone's clone with it, not even through a link inside `target/`; and a number too large in a citation mark no longer freezes the window, and a big number the app can still read, but that goes past the last source, is dropped alone without erasing the rest of the mark.
- Fourth review round: removing the chosen model is now a step that can be undone (the file is set aside, the empty choice is saved, and only then is the file deleted; if saving fails, the file comes back and the choice stays; and if the app closes halfway, the model goes back in place the next time it opens; if even that fails, the window says so and tries again each time the screen opens); the "ready" notice is sent in the same step that installs the server, so a lock right after it never leaves the window thinking a stopped server is ready; a mark with spaces inside, such as `[ 1 ]`, becomes a citation in the window as the app already counted it, and one with a sign, such as `[+1]`, stays as text on both sides; and Stop closes the connection to the server at once, instead of leaving it open until the next question.
- Private channel for the model's server: it used to listen on a 127.0.0.1 port, and any program on the computer, including another user's, could try to take that port in its place or knock on it. Now it answers on a Unix socket inside a 0700 folder created on the spot, the app checks through the operating system, on every connection that carries the password or a passage, before sending a single byte, that the process on the other end is the one it started, and the server starts with an empty environment, receiving only the name; the password comes down a pipe it reads once at start, and is not kept anywhere other programs can read. It is like swapping a room with a number on the door, which anyone in the building can look for, for a room whose only key is in your pocket, and still checking the face of whoever is inside every time the door opens: if someone swaps the socket file after the server is up, the next connection meets the impostor and the app hangs up without handing over the token or a passage. On Linux the app also asks the system not to let any other program, even one running as you, look into its memory, where the vault key lives. Only the startup probe, a fixed `GET /health` that carries nothing secret, goes without that check. What stays outside the app's protection is the server's own memory, which receives the password and the passages and which the app cannot close: another program of yours can look into it where the system lets one program inspect another (Ubuntu does not, by default), and what malware running as you can do anyway, such as swapping files or logging keys; no app prevents that.
- Plan: phase 12 is added, replacing MUI with Material Web (the official Material 3 components), after this phase.

### v0.3.1: local voice

**Adjustments**

- Phase 3 of the plan: dictation and transcription with Whisper running on this computer. The microphone button in the note's toolbar records while you speak, and the text of each sentence lands at the cursor as soon as you pause. The button next to it transcribes an audio file (WAV, MP3, M4A, AAC, OGG or FLAC, up to an hour) and puts the text in the note with the time of each passage, such as `[01:24] we agreed on the delivery`.
- The **Voz** (Voice) dialog, in the sidebar, offers three models (Light, Balanced and Accurate, from about 60 MB to 570 MB) and the spoken language. Each model is downloaded once and checked against the SHA-256 pinned in the code, and a voice detector (Silero) keeps Whisper from inventing sentences in silence. Phrases Whisper tends to make up, such as "Thanks for watching", are dropped when they are all it heard, and so are its notes on sounds, such as "[Background noise]" or "(laughs)".
- Sound never touches the disk: the microphone and the file are read in memory, converted to 16 kHz and wiped (`zeroize`) as soon as they become text. Keeping the audio itself inside the note waits for encrypted attachments.
- On macOS, the system asks for microphone permission with a message explaining this use.
- Phase 11 joined the [maturity plan](docs/PLANO-DE-MATURIDADE.md#fase-11--modelos-tipos-de-nota-e-agentes-de-ia) (in Portuguese): page templates (planner, storyboard, Cornell, kanban and more), new note types (code, table, Mermaid, mind map, dashboard), AI in writing and an MCP server with a CLI for agents such as Cursor, Claude Code and Codex.
- Phase 10 (cryptography audit) now includes post-quantum preparation, following the principles of [CIRG statement 1](https://cirg.org/statements/1/): hybrid X25519 + ML-KEM-1024 sharing envelopes, Ed25519 + ML-DSA-87 signatures, an algorithm identifier in every format so a scheme can be swapped by key-epoch rotation, and a backup from another family (SLH-DSA).
- Design guide for people working on the app: the [Material 3 Expressive](.claude/skills/material-expressive-skill/SKILL.md) skill (MIT license) lives in `.claude/skills/`. Claude Code loads it on its own when the work touches the interface, and it guides color, typography, shape, motion, states and accessibility. Since the app uses Material Web, it comes in through the `--md-sys-*` tokens ([source and usage](.claude/skills/material-expressive-skill/ORIGEM.md), in Portuguese).
- Review fixes: dictated text goes into its own paragraph when the cursor is at the end of a block, and it never goes into a note open only for reading (the app says so instead of losing it); closing the note while dictating stops the recording; a failure in the last piece no longer throws away what was already transcribed; switching models twice in a row no longer lets an old load win; an interrupted download leaves no half-written file on disk; and "music" or "laughter" said on purpose stays in the text, only the bracketed sound note is dropped; and a file holding only hum or silence is refused instead of turning into a made-up sentence.
- The voice engine (whisper.cpp) is now built for a portable processor baseline (AVX2) instead of only for the machine that builds it; before, an app built on a newer machine could crash with "illegal instruction" on an older computer, as happened in CI.

### v0.3.0: search by meaning

**Adjustments**

- Plan phase 2: search finds notes by meaning, not only by words. "Hypertension" finds the note that says "high blood pressure". The **Busca por sentido** (search by meaning) button at the top of the sidebar downloads the model once (multilingual-e5-small, MIT license, about 490 MB), checks each file against the SHA-256 pinned in the code, and turns the search on. Results found only by meaning carry a "por sentido" label.
- The model runs on this computer, in pure Rust (candle). Passages and vectors live inside the SQLCipher vault, encrypted like the notes; a test checks that neither the text nor the numbers are readable in the file.
- Notes are indexed in the background, in batches, only the ones that changed. The vault is held for tens of milliseconds at most each time (53 ms in the 10,000-note test), so the interface does not freeze. A note edited while it was being indexed never gets stale vectors: it goes back in the queue.
- The search bar merges the word list and the meaning list with reciprocal rank fusion: a note at the top of both comes first, and one found only by meaning still shows.
- Change from the plan: instead of fastembed with ONNX and sqlite-vec, the model runs on candle and vectors sit in an ordinary table, compared one by one in Rust. The project forbids `unsafe` code and C extensions loaded into SQLite; comparing one by one is exact and takes a few milliseconds at the size of a personal vault. The Rig adapter moves to phase 4.
- New CI: a job downloads the model at the pinned revision, checks the hashes and tests synonym search with the real model.
- Plan: phase 10 is added, an audit of the end-to-end encryption after the Científico tab, with a test that looks for plain text in everything that leaves the device and a screen that shows what the server receives.
- Review fixes: the meaning list leaves out trashed notes before ranking, so a long deleted note no longer pushes a live note out; deleting a note for good also drops its vectors from memory; a model that finishes loading after it was deleted is discarded; if the preference cannot be saved, the app says so instead of reporting success; and a download error leaves the dialog once a retry works.

### v0.2.9: test environment and README in four languages

**Adjustments**

- Plan phase 0: a Dockerfile for the sync server and a compose file with Postgres in `deploy/`, with the steps to run it on Dokploy on a VPS ([deploy/README.md](deploy/README.md), in Portuguese). The server and the database start healthy and notes are stored in Postgres.
- Plan phase 1: this README in English, [Spanish](README.es.md) and [Chinese](README.zh-CN.md), with a language bar at the top. The Portuguese version remains the reference.
- Phase 9 added to the plan: the Scientific tab, after the AI phases, with article records and structured summaries by the local AI, open icons (MIT, ISC and CC0) and colors on folders, and covers made in Quarkdown.
- New CI: builds the server image and starts the compose stack on every server change, and warns (without failing) when the Portuguese README changes and the translations fall behind.

### v0.2.8: maturity plan

**Adjustments**

- New [maturity plan](docs/PLANO-DE-MATURIDADE.md) (in Portuguese): the nine-phase path until the app is ready to be opened up, with a test environment on a VPS, README in English, Spanish and Chinese, semantic search, local voice with Whisper, asking questions of your notes, agent memory, the app in four languages and an opening gate.
- Two new diagrams: the local AI architecture (`docs/diagrams/ia-local.png`) and the map of the phases (`docs/diagrams/plano-maturidade.png`).
- Documentation only: no app code changed in this version.

### v0.2.7: repository showcase

**Adjustments**

- Badges at the top of the README: CI and security check status, version, licenses, zero knowledge and the main technologies, plus a row of shortcuts.
- Standard GitHub documents: `CONTRIBUTING.md`, `SECURITY.md`, `SUPPORT.md`, `CODE_OF_CONDUCT.md` and `CHANGELOG.md`, presented in the [Contributing, security and support](README.en.md#contributing) section.
- Issue forms for bugs and improvements (no blank issues, with the path for private security reports), a pull request template with a checklist, and `CODEOWNERS`.

### v0.2.6: the password keeps working after a new phrase

**Bugs**

- Generating a new recovery phrase made the password stop opening the vault: the password is bound to the header version, and the new phrase bumped the version without binding the password again. Now generating the phrase asks for the current password and binds it to the new version. A wrong password is rejected before anything is written and counts toward the same wait as the front door. No button in the app used this function yet, so no vault was affected.

### v0.2.5: old findings from Semgrep and the automated review

The first full scan on GitHub found two issues that were already on `main` before the security plugin, and the automated review of this PR found four more in the v0.2.3 and v0.2.4 code.

**Bugs**

- The app looked for the Quarkdown engine in three places, including an environment variable and a development folder, even in the production build. Now the production build only uses the engine that the installer puts next to the app; the other two paths stay only in the development build.
- The example that generates the screenshot vault reads the output folder from the command line. It is legitimate use, with no security decision; it is now marked with the reason, so Semgrep does not flag it again.
- Behind a proxy, the server read the first field of the address header, which the client itself can write. That made it possible to change address on every request and escape the login and connection limits. Now only the last field counts, the one the proxy appends.
- With the vault open in two windows, the window opened first still accepted the old password to change the password, and overwrote the change made in the other one. Now the change checks the password against the header on disk and builds on top of it.
- The local gate passed as "no test parameters" when `cargo tree` failed. Now a `cargo tree` failure brings the gate down.
- The test that wrong recovery phrases count toward the wait used an invalid phrase, which does not even get counted. Now it uses a valid phrase from another vault and checks that the wait starts.

### v0.2.4: penetration testing and security on GitHub

**Adjustments**

- Penetration testing of the cryptography and the sync server: 32 attack tests (tampering, replay, rollback to an old header, Argon2 downgrade, forged envelopes and epochs, repeated logins, hostile frames), all blocked. Details in [Penetration testing](docs/SEGURANCA.en.md#penetration-testing).
- The three scanners now also run on GitHub, on every pull request, on `main` and every Monday.
- The gate checks that the Argon2 test parameter does not get into the app build or the server build.

**Bugs**

- The history scan with TruffleHog failed when the repository was a git worktree. It now mounts the common git database.

**Left for later**

- Running Semgrep and Trivy from here: Docker Hub refused to download the images (download limit). The first full scan comes from the GitHub workflow.

### v0.2.3: security plugin and sign-in screenshots

**Adjustments**

- Three security checks as git hooks, each in a container with a pinned version: TruffleHog looks for secrets on commit, Semgrep looks for dangerous code and Trivy looks for dependencies with known flaws on push. Details in [Security checks](docs/SEGURANCA.en.md#security-checks).
- README with real screenshots of the new sign-in screens: weak password, good password, password change and wait after mistakes.

**Bugs**

- The password strength meter rode up over the hint when the hint took three lines. Now it sits right below the hint.
- The v0.2.2 login had been merged into the fixes branch, not into `main`. This PR brings it to `main`.
- A weak password typed with full-width letters (like ｐａｓｓｗｏｒｄ) passed the strength score, but turned into the common password when opening the vault. Now the score is given to the already normalized password (NFKC), the same one that derives the key.
- If the computer clock went back in time during the wait, the wait restarted from zero and could last longer than it should. Now it counts from the new time without going past the remaining time.
- Two wrong attempts at the same time could count as one. Now they are queued and all of them count.
- On the server, a flood of new addresses made the limiter sweep the whole table on every connection. Now it sweeps at most once every 10 seconds.
- If the app could not evaluate the password, the screen treated it as good. Now it shows that it could not, keeps the button locked and retries by itself.
- The screen kept a copy of the password after the field was cleared. Now it discards it.

### v0.2.2: robust vault sign-in

**Adjustments**

- New password with at least 12 characters and a minimum strength of 3 out of 4 (zxcvbn), with an on-screen meter that uses the same rule as the Rust code.
- Button to show and hide the password, and correct autofill (new or current password) for password managers.
- After 5 mistakes on the password or the 24 words, a wait that doubles from 30 s up to 15 min and survives restarting the app.
- Changing the password from the side menu, asking for the current one; the 24 words stay the same.
- On the server, per-address caps on connections, logins with a forged signature, new accounts and link lookups.

**Bugs**

- A clippy warning in a core test broke the local gate.

### v0.2.1: fixes from the PR #2 review

**On the device**

- A revocation arrived and got lost if the note was outside the active targets. Now it gets marked anyway.
- Edits that could not go out (read-only note, stuck behind a new key, not followed) took up the batch and blocked those of other notes. Now the queue is read in pages and only counts what actually goes out.
- Removing a member, generating the new key and queuing the epoch became a single operation: either all of it happens, or none of it.
- Accepting an invite writes the note, the key and the owner together, in one transaction. Before, a failure halfway left a shared note without an owner, which passed for a note of your own.
- A new attempt to accept an invite now also redoes the note's entry in the index, in case that was the part that failed.
- The invite and the reply are marked together, at the end of accepting.
- A read-only note no longer accepts imports.
- Sharing or compacting that fails gives back the edits it had reserved; compacting rejects a nonexistent note.
- Old invites (protocol 1) open again; the context of new ones is still covered by the signature.

**On the server**

- The revocation notice is now listened to before the device registers; if the channel lags or closes, the session drops (fail closed).
- The write check and the write happen in the same document turn as `Grant` and `Revoke`, with no gap for a role change in between.
- The rejection of a write is sent after releasing that turn. Before, a client that did not read the replies could hold the document for everyone.
- When subscribing to a document, the live channel and the access read happen in the same document turn. Before, revoking and restoring access in that interval could cut off live updates.
- The invite and account channels are subscribed with the map locked, with no race against the periodic cleanup.

**Left for later, on purpose**

- The scan of pending edits starts over from the beginning on every cycle. It only gets in the way with more than 16 thousand edits stuck in front of one that can go out; a wrap-around cursor would solve it, at the cost of sending a note's edits out of order.

## What changed in v0.2

v0.1 left an honest list of "for later" items. This version solves
almost all of them:

| v0.1 item | How it stands in v0.2 |
|---|---|
| Someone removed from a note kept reading what came after | Key rotation on unshare, with epochs signed by the owner |
| Contacts were just a hexadecimal code | Fingerprint, TOFU verification and **a name you choose** |
| An old invite could be replayed | Invites already seen are recorded (anti-replay) and the header has an anti-rollback generation |
| Every share granted edit rights | Viewer and editor roles, validated in the core and on the server |
| The CRDT history only grew | History compaction on the server, starting from a base |
| A lost device kept its access | Device list and revocation signed by the account identity |
| The server was only tested against Postgres | CI also tests against pgrust |
| Passwords stayed in memory | `zeroize` on passwords and derived keys |
| Undo on the canvas broke after a remote change | Undo stack that respects changes from other devices |
| The share button disappeared in narrow windows | Button pinned to the right of the bar and in the corner of the canvas; the bar scrolls internally |
| The note list showed raw markup (`.box`, table rows) | Clean text summary, without code, formulas or block calls |
| The editor painted indented call bodies as code | Indented block rule removed, as in the engine |
| The invite stayed open after being answered | The invite box closes by itself when none are left |

Left for a future version, on purpose:

- **OPAQUE.** Does not apply here: login between devices already uses Ed25519 identities and no password ever reaches the server.
- **LISTEN/NOTIFY in the relay.** Only needed with several server processes; today an in-memory hub is enough.
- **Master key rotation.** Requires re-encrypting the whole vault; it comes together with password change.
- **Encrypted attachments.** Images and PDFs inside notes, with a key per file.
- **Device names.** Today the list shows the identifier; a readable name ("work laptop") is the natural next step.
