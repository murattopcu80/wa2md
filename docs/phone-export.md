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

Input: a zip file, an extracted folder, or a folder that contains several zips. Python 3 and the `wasmtime` package are needed.

```
python wa2md.py "C:\Users\user\Downloads\WhatsApp Chat with Ali Veli.zip" --out C:\Users\user\wa-out
python wa2md.py C:\Users\user\exports --out C:\Users\user\wa-out --only "ali,veli" --from 2026-01-01 --to 2026-11-14
```

Input files are never touched; on a re-run only its own `.md` file is written and media of the same size is skipped.

## What is read from the export

- **Several `.txt` files:** the chat is the one with the most message lines (then the larger file). A `.txt` that the chat sends as an attachment is never taken for the chat; it is handled like any attachment. The console says which file was read and which were skipped (anonymous mode: line counts and sizes only). `--chat-file NAME` names the file instead.
- **One line format per file:** the export writes every message line in the same format, so the first message line decides it: Android (`date, time - `) or iOS (`[date, time] `), the separators, position and number of digits of the year, seconds, AM/PM and the comma. A line of any other format, for example pasted from another chat, stays part of the message it is in; what is masked in it does not get less. The console says how many such lines there were. Two exports pasted into one file are therefore not two chats: a high number means that the second one was not read as messages; convert it on its own.
- **Day and month:** a number above 12 can only be the day. These dates are counted on both sides and the larger count wins (the console reports a conflict, and a result that contradicts the time order of the messages). With a tie, or no number above 12, the order in which the messages go forward in time is taken (also reported); if that says nothing either: month/day with AM/PM, else day/month. Dates with `.`, `/` or `-` and year-first dates (year, month, day) are read.
- **Invalid dates are not dropped:** a record whose date does not exist is no message of its own; its text stays in the message before it (at the top when there is none). The console says how many there were. This is a warning, the exit code stays 0; if no record has a valid date, nothing is written and the exit code is 1. Lines before the first message are kept at the top in the same way.
- **iOS groups:** system lines carry the group name in place of a sender. When the file name does not say that name, it is found in the lines, so these lines are still written as system lines and the group is not counted as a participant.
