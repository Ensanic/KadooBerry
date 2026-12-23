# KadooBerry browser control

1. Open the extensions page in Chromium or Edge, enable Developer mode, choose **Load unpacked** and select this directory.
2. In KadooBerry desktop, open Settings → Browser & local control → Start local control. Copy the pairing code.
3. Open the extension and paste the code. Clear the clipboard after pairing. The code grants permission to pause and disconnect the VPN. Share it only with trusted local clients.
4. To revoke access, press Stop in KadooBerry or rotate the code. Unlink clears the browser session only. Access expires after eight hours or on desktop exit. Browser restarts require pairing again.

The extension runs only while its popup is open. It requests session storage and loopback access. It does not read tabs or inject content scripts. All controls affect the desktop connection, including other apps.

## Local scripts

Split the pairing code at the first colon into PORT and TOKEN. Send an empty HTTP/1.1 POST to `http://127.0.0.1:PORT/v1/status` with `Authorization: Bearer TOKEN`. Other supported actions are `connect`, `pause`, `resume` and `disconnect`. Responses contain phase and blocked state only. Use literal loopback, disable redirects and never send the token via a URL. Privacy mode rejects requests. A rejected request returns HTTP 403.
