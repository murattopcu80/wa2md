[README](../README.md) | **English** | [Türkçe](tr/phone-export.md)

# 2. Export from the phone (alternative)

1. Open the chat in WhatsApp.
2. Android: top right **⋮** → **More** → **Export chat**. iOS: tap the contact/group name at the top → **Export Chat**.
3. Choose **Include media**.
4. Move the resulting zip file to the computer (e-mail, Drive, cable, etc.).

Note: WhatsApp limits the export. About 10,000 of the latest messages with media, about 40,000 without media, are exported. Older messages are not in the file.

```
python wa2md.py <input> [<input>...] --out <folder> [--only "name1,name2"] [--chat-file FILE] [--from YYYY-MM-DD] [--to YYYY-MM-DD] [--name NAME]
               [--no-media] [--copy-documents] [--extra-names "First Last,Name2" | --extra-names @names.txt]
               [--review-dir FOLDER] [--no-dictionary] [--no-anonymize] [--lang en|tr]
```

Input: a zip file, an extracted folder, a folder that contains several zips, the zip of WhatsApp Web's own **Export chat**, or the JSON of WhatsApp-Chat-Exporter (both below). Python 3 and the `wasmtime` package are needed.

```
python wa2md.py "C:\Users\user\Downloads\WhatsApp Chat with Ali Veli.zip" --out C:\Users\user\wa-out
python wa2md.py C:\Users\user\exports --out C:\Users\user\wa-out --only "ali,veli" --from 2026-01-01 --to 2026-11-14
```

Input files are never touched; on a re-run only its own `.md` file is written and media of the same size is skipped.

## What is read from the export

- **Several `.txt` files:** the chat is the one with the most message lines (then the larger file). A `.txt` that the chat sends as an attachment is never taken for the chat; it is handled like any attachment. The console says which file was read and which were skipped (anonymous mode: line counts and sizes only). `--chat-file NAME` names the file instead.
- **Several chats in folders of one zip or folder:** each folder with a chat file is converted as a chat of its own, with its own attachments. `--chat-file "Folder/_chat.txt"` reads one of them. Chat files side by side in one folder are not split (nobody can tell whose the attachments are, and one of them can be a sent file): the rule above applies. A `.txt` of the input that is neither read nor an attachment, for example one in an unknown date format, is named on the console (anonymous mode: counted).
- **Two chats of one name** in a run get two folders: `Name`, `Name (2)`. A new run writes to the same folders as before.
- **One line format per file:** the export writes every message line in the same format, so the first message line decides it: Android (`date, time - `) or iOS (`[date, time] `), the separators, position and number of digits of the year, seconds, AM/PM and the comma. A line of any other format, for example pasted from another chat, stays part of the message it is in; what is masked in it does not get less. The console says how many such lines there were. When they outnumber the lines of the file's format, it says **THE CHAT WAS NOT READ PROPERLY** with both counts: the first message line is then probably a note or a pasted line and not the export's own (or a second, longer export was pasted into the file). When no message with a sender comes out at all, that is an error: nothing is written for the chat, and the exit code is 1 when no other chat of the run was converted.
- **Day part before the time:** `9:05 PM` and `ÖS 1:05` are both read (ÖÖ 12:05 is 00:05, ÖS 1:05 is 13:05). The second is the Turkish 12-hour pattern `a h:mm` of [CLDR](https://github.com/unicode-org/cldr-json/blob/7d2b9cb11cec08f4d333ad73209deb3df0711c3b/cldr-json/cldr-dates-full/main/tr/ca-gregorian.json#L378) (`"hm": "a h:mm"`). **Unverified:** we have not seen a real export written like this. A pasted line with the day part first that does not have the file's format stays plain text.
- **Day and month:** a number above 12 can only be the day. These dates are counted on both sides and the larger count wins (the console reports a conflict, and a result that contradicts the time order of the messages). With a tie, or no number above 12, the order in which the messages go forward in time is taken (also reported); if that says nothing either: month/day with AM/PM after the time, else day/month. Dates with `.`, `/` or `-` and year-first dates (year, month, day) are read.
- **Pasted lines of the same format:** a pasted line that has exactly the file's own format cannot be told apart from a message, so it is read as one. When a message is more than 30 days older than the one before it, the console says how often that happens and gives the first such date: check the chat there. Smaller steps back give no warning: a clock change moves a time by hours, and WhatsApp keeps a message it cannot deliver for [up to 30 days](https://www.whatsapp.com/legal/privacy-policy). A pasted line less than 30 days older than the message before it is therefore not noticed.
- **Invalid dates are not dropped:** a record whose date does not exist is no message of its own; its text stays in the message before it (at the top when there is none). The console says how many there were. This is a warning, the exit code stays 0; if no record has a valid date, nothing is written and the exit code is 1. Lines before the first message are kept at the top in the same way.
- **iOS groups:** system lines carry the group name in place of a sender. When the file name does not say that name, it is found in the lines, so these lines are still written as system lines and the group is not counted as a participant.

**At the end** every chat has one summary line with the number of messages (system lines not counted), the first and the last date written: compare them with the chat on the phone.

## The zip of WhatsApp Web / Desktop ("Export chat")

Not the collector of [whatsapp-web.md](whatsapp-web.md), but the export that WhatsApp Web itself offers ([WhatsApp help](https://faq.whatsapp.com/1180414079177245/?cms_platform=web)): a zip named after the chat, with `chat.txt` and `chat.md`, without media. Give the zip to `wa2md.py` like a phone export; `chat.txt` is read.

- The chat is named after the zip (or the folder), because the file name does not say it.
- Rows with `- ` in place of the sender are system lines. `You` is the exporting person; when anonymizing, the word "you" in the texts stays. In a system row with a colon every word that is not one of WhatsApp's own is taken for a name and masked, also in the messages.
- These rules apply only when the first message line is such a system row, or when there is one further down and `chat.md` lies beside a text without direction marks. Otherwise the file is read as a phone export, which masks more.
- **Unverified:** we have not seen a real file of this export. The form is taken from the description of others who read real ones ([source](https://github.com/AxiomLC/relate-comms-graph/blob/80ac197f325827d66464a4a9dd6737ce66c54fce/relate_comms/adapters/whatsapp.py)). How a WhatsApp Web in Turkish (or another language) writes `You` and the other fixed words is not known; there the own name is treated like any other name. Compare the message count with the chat.

## JSON of WhatsApp-Chat-Exporter

[WhatsApp-Chat-Exporter](https://github.com/KnugiHK/WhatsApp-Chat-Exporter) is a separate program that reads the WhatsApp database of a phone or backup. wa2md converts the file it writes with `--json` (one file or one per chat):

```
python wa2md.py result.json --out <folder>
```

- Input: the `.json` file, or a folder or zip that holds it. In a folder or zip it is recognised by its content; other `.json` files are ignored there. If a chat `.txt` lies beside it, the `.txt` is read and the console says so. Chats further down (another JSON, a chat `.txt` in a folder) are not converted, but the console names them (anonymous mode: counts them). Media is copied when it lies in the exporter's folder structure next to the JSON, never from outside that folder.
- Every chat with messages is converted; `--only` selects. Chats without messages (the address book) are skipped and counted, and their names are masked when they occur in a text, like names given with `--extra-names`: also the first name alone and in any spelling. A short contact name that is also a word ("Al") therefore masks that word.
- Damaged fields and messages are left out and counted; the rest is converted.
- Messages of a kind that is not read stand in the output as "unsupported message"; the console says how many. The format of `--telegram` is not read.
- Own messages have the sender `Me`. Times are those the exporter wrote. When anonymizing, the coordinates of a shared location are left out.
- **Unverified:** written from the source code of the exporter and tested with invented JSON, not with the export of a real phone.
