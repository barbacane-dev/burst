# Notifications

Burst alerts you to new messages with browser notifications while a Burst tab is open, and with push notifications when none is.

## Browser Notifications

When a message arrives that your preference for its channel covers, and the Burst tab is not active, a browser notification appears naming the author and the channel, with a preview of the message. Clicking it opens the channel.

You are never notified of your own messages.

Your browser will prompt you to allow notifications the first time. You must grant permission for notifications to work.

## Push Notifications

Push notifications reach you with no Burst window open, on your computer and on your phone.

Open **Settings**, find **Notifications**, and click **Turn on** beside **Push notifications on this device**. Your browser asks for permission the first time. Turn push on in each browser you want notified in.

Burst sends a push only while no Burst window of yours is in use: while you are working in Burst on your computer, your phone stays quiet. A Burst window counts as in use while it is visible and focused and you used it in the last few minutes. Pushes follow the same rules as browser notifications: your preference for each channel, and do not disturb. Clicking one opens its channel, or its thread for a reply.

### iPhone and iPad

Safari delivers push notifications only to an app on the Home Screen, from iOS and iPadOS 16.4. Add Burst to your Home Screen first ([Installing the App](app.md)), open it from there, then turn push on in **Settings**.

### Your Devices

**Settings** lists the browsers that receive your pushes, **This device** marking the one you are using. **Remove** stops pushes to one, such as a phone you no longer have. Signing out stops pushes in that browser; turn them on again after signing back in.

If your browser blocks notifications for the site, **Settings** says so: allow them in the browser's site settings, then turn push on.

Administrators can turn push off, or leave the message text out of pushes so they name only the author and the channel ([`[push]`](../reference/configuration.md#push)).

## Per-Channel Preferences

You can control notifications for each channel independently. Click the gear in the channel header to open **Channel settings**, and choose under **Notify me about**:

| Setting | Behavior |
|---------|----------|
| **All new messages** (default) | Notified on every new message |
| **Mentions only** | Notified only when someone `@mentions` you |
| **Nothing** | No notifications from this channel |

## @Mentions

Type `@` in the composer to see an autocomplete list of users. Selecting a user inserts an `@username` mention in your message. Mentions are highlighted in the conversation.

When someone mentions you, you are notified if your preference for the channel is **All** or **Mentions**. **Nothing** stays silent, mentions included.

## @channel and @here

Two mentions address more than one person. Both appear at the top of the autocomplete list.

| Mention | Reaches |
|---------|---------|
| `@channel` | Every member of the channel |
| `@here` | The members who are online when the message is sent |

Each counts as a mention for every member it reaches, so it notifies members whose preference is **Mentions**, and does not notify members whose preference is **Nothing**. The author is never included.

A member who is offline is mentioned by `@channel` and not by `@here`. Use `@here` for something that only matters to whoever is around right now.

Because `channel` and `here` always mean these two, a user with either as their username cannot be mentioned by name.

## Do Not Disturb

Do not disturb holds back all notifications, mentions included. Messages still count as unread, and mentions are still recorded, so nothing is lost: you just are not alerted. Others see a bell-off mark beside your name while you are quiet.

Open **Settings** and find **Do not disturb**.

### Pausing

Click **30 minutes**, **1 hour**, **2 hours** or **Until tomorrow 9:00** to pause notifications now. **Resume notifications** ends a pause early.

### Quiet Hours

Tick **Quiet hours**, set the start and end times, choose the days, and click **Save quiet hours**. The times are in the time zone of the browser you set them from, shown beside them, and follow its daylight-saving changes.

A window that ends earlier than it starts runs overnight: 22:00 to 07:00 on Friday covers Friday night into Saturday morning. The days are the days a window starts on.

A pause and quiet hours can both be set. You are quiet while either one is in effect.

## Tips

- Set noisy channels to **Mentions** to reduce notification fatigue. You will still hear `@channel`, and `@here` while you are online.
- Use **Nothing** for channels you read on your own schedule (e.g., announcements).
- Notifications only work over HTTPS (or localhost in development).
