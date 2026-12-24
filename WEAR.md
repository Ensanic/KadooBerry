# KadooBerry on Wear OS

Use **KadooBerry-WearOS.apk** on the watch and **KadooBerry-Android-Universal.apk** on the phone. Choose both from the [same release](https://github.com/Kasra-Borjloo/KadooBerry/releases). Both use the same package and release key. The watch build is part of the 3.0 beta line (currently 3.0.0-beta.5) and is experimental. The phone widget and watch tile show the linked peer status, and either device can connect or disconnect the other once linked. It can use a server without a phone once configured, provided the watch OS offers the Android VPN permission dialog.

## Install over Wi-Fi

1. Install [Android SDK Platform Tools](https://developer.android.com/tools/releases/platform-tools) on your computer. Open a terminal in the download directory with adb available. Put the watch and computer on the same trusted Wi-Fi.
2. On the watch, open Settings → System → About → Versions. Tap Build number repeatedly until Developer options appear. Enable ADB debugging and Wireless debugging. Menu labels vary by manufacturer.
3. Select **Pair new device**. Replace the uppercase values below with the address and pairing port on that screen. Enter the temporary code only in your own terminal. Return to the Wireless debugging screen for the **connection** port, which is usually different.

```sh
adb pair WATCH_IP:PAIR_PORT
adb connect WATCH_IP:CONNECT_PORT
adb devices
adb -s WATCH_IP:CONNECT_PORT install -r KadooBerry-WearOS.apk
adb disconnect WATCH_IP:CONNECT_PORT
```

4. Disable wireless debugging and ADB debugging after the installation. See Google's [Wear debugging guide](https://developer.android.com/training/wearables/get-started/debugging) and [ADB reference](https://developer.android.com/tools/adb) if the watch does not appear.

## Connect and link

* To use the watch alone, choose **Import**, select a server and tap **Connect**. Approve the system VPN dialog on the watch. If the firmware lacks this dialog, use the phone controls instead. The watch cannot establish its own VPN without OS approval.
* For remote controls, pair the watch normally with the Android phone. The [Wear Data Layer](https://developer.android.com/training/wearables/data/overview) needs Google Play services. Keep exactly one paired peer nearby while linking. On the phone, select Settings → Android controls → **Link watch**. On the watch, select **Link phone**. Both sides need to opt in. App lock and privacy mode suspend the link.
* To copy a configuration, open both apps and disconnect the receiver first. Select **Send encrypted backup** on the source. Enter at least eight characters. On the recipient select **Review incoming backup**, enter the same password and confirm **Restore**. This replaces the receiving configuration, including servers, subscriptions, profiles, budgets and network settings. It is a snapshot, not a continuous merge. The password stays on the devices. Transfers are limited to 90,000 bytes. Pending backups stay in memory only.
* Connect once locally on each device before using remote actions. Pin the KadooBerry tile on the watch or add the phone widget. A tap with expired peer status requests a refresh. Try again after the status changes. OS background restrictions may require opening the app on the target device.
* To revoke the link, select **Unlink** on both devices. Unlinking keeps any configuration you already restored.
