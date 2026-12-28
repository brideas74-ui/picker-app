=== Setup guide
## 1. Load the code onto Picker
- In the Arduino IDE, install the ESP8266 core 3.1.x and the ArduinoJson 7 library.
- ESP: open PickAI_ESP8266.ino, choose Generic ESP8266 Module, Flash 1MB (FS: none), and upload over USB. Saved WiFi networks are kept.
- Uno: open kombinasyon_demo.ino, choose Arduino Uno, and upload.
## 2. Connect Picker to WiFi
- On Picker open PickSettings > Scan WiFi, choose your network and type the password.
## 3. Pair Picker with your account
- On Picker set a password (8 to 32 characters) under PickSettings > Device pass.
- Note the code under PickSettings > Device code, then open PickAI so Picker reaches the site.
- On this site sign in, open Account > My Picker, enter the code and password, and press Pair.
## 4. Install the app
- Open the Download tab and get the file for your system.
- Start the app, sign in, and follow "Setting you up".
- For AI in the app, add your own Groq key in the Ask tab.

=== Troubleshooting
## Picker does not connect
- Check the WiFi name and password, and use a 2.4 GHz network. Restart Picker and try Scan WiFi again.
## The download buttons are faded
- No download is available yet, or the list could not be loaded. Wait a few minutes and reload the page.
## Windows shows a warning
- The app is not signed with a paid certificate. Choose More info > Run anyway, only for a file downloaded from this site.
## The Mac will not open the app
- Open System Settings > Privacy & Security and choose Open Anyway.
## The app cannot control the computer
- Turn the Picker agent on. On a Mac also allow Picker under Privacy & Security > Accessibility.

=== What's new
## Latest version
- Ask and Computer chats have a new look, with a label for each command.
- The app can use the natural voice again.
- "Pop out chat" is now an app feature: a small window that stays on top.
- Mac users choose Apple silicon or Intel right on the site.
- New Help pages.

=== Privacy
## Stored on the site
- Your account, files, settings, history, share links and Picker pairing. The device password is stored only as a salted hash.
- "Delete my account" in the Account tab removes these.
## Kept on your computer
- In the app, your Groq key and sign-in session stay on your computer. Questions and voice recordings go straight from the app to Groq.
## Sent elsewhere
- On the website, AI questions and voice recordings go through the site to Groq.
- With the natural voice, the text to be spoken goes to the site, which uses Microsoft's online speech service.
- Screen reading happens on your computer, but the text it reads is sent to the AI to answer you.
- WiFi passwords added from the app travel unencrypted over your local network.

=== Commands
## Try these
- open YouTube
- what is on my screen?
- press download chat
- open the second video
- volume up 3 times
It is impossible to write all the commands, because it's all inside you: with your creativity, there are infinite combinations of commands.
