---
id: custom-scene-settings
title: Custom scenes
group: reference
place: settings/custom-scenes
tour: custom-scene-settings
---

# Custom scenes

A [custom scene](scenes.md#custom) is a drawing that moves, written for one scene by a model and filmed by a browser on this computer. [Settings › Custom scenes](bardo:go/settings/custom-scenes) shows which browsers can do it and picks the one that does. Testing and filming are free. Who writes the scenes is a choice of its own, **Scene writing**, in [Settings › Who does the work](ai-providers.md#scene-writing). [Show me around](bardo:tour/custom-scene-settings).

<a id="browsers"></a>
## The browsers on this computer

Bardo looks for Edge, Chrome, Brave and Helium in their usual places. It opens the browser out of sight, with an empty profile made for the run and removed after: none of your tabs, sign-ins or history are there, and a browser you have open is left alone. The page has no scripts and no network. No port is opened, and nothing is sent anywhere.

A browser films only after it passes a test. Bardo has it film a page it knows and compares the pictures, then checks that nothing in the browser can reach the network. Each browser found shows **Passed**, with its version, or **Did not pass**, with what failed:

| What it says | What to do |
| --- | --- |
| It did not start | Its own sandbox may be blocked on this computer. Bardo never turns that off: update the browser, or use another |
| It did not let Bardo control it | Some workplaces turn remote debugging off by policy. Use another browser, or ask whoever manages the computer |
| It opened no page that answers, drew the test page wrong, or took too long | Update it, close what weighs on the computer and test again |
| It could not be kept off the network | Use another browser: Bardo never films with this one |
| Opera is left out | It sometimes loses part of a moving drawing. Use another browser |

**When none passes**, **Custom** stays in **What it shows** but cannot be picked, and says why. The scenes already made keep playing and the video still renders: a clip that cannot be filmed again can be kept as it is. Update Edge, or install Chrome, then test again.

<a id="test"></a>
## Testing again

The test runs by itself the first time Bardo needs a browser after it opens, and when you open this page. **Test again** ([show me](bardo:show/settings/custom-scenes#settings-browser-test)) runs it in every browser found: after an update, after installing another, or after a policy changed. It takes up to a minute for each. A browser that was updated is tested again before it films; the clips already made stay as they are.

<a id="choice"></a>
## Which one films

**Film with** starts on **Automatic**: the first that passes, in the order Edge, Chrome, Brave, Helium. If one stops passing, the next takes its place. Pick a browser and only that one films: when it stops passing, filming stops and says so, and Bardo never puts another in its place. The page says so too when the one you picked did not pass and another did: pick **Automatic** or that one.

**Use another…** picks the program of any other browser built on Chromium. It is tested like the others.

The choice and the results belong to this computer: they are never in the [settings file](backup.md#settings-file), a backup or a project package.
