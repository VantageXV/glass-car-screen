package carscreen;

import android.annotation.SuppressLint;
import android.content.Context;
import android.content.ContextWrapper;
import android.graphics.Bitmap;
import android.media.MediaMetadata;
import android.media.session.MediaController;
import android.media.session.MediaSessionManager;
import android.media.session.PlaybackState;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.util.Base64;

import org.json.JSONException;
import org.json.JSONObject;

import java.io.BufferedReader;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.PrintWriter;
import java.io.StringWriter;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.List;
import java.util.zip.CRC32;

/**
 * Tells the PC what the phone is playing, and passes the PC's play, pause and seek on.
 *
 * <p>Run by adb with app_process, so it installs nothing and ends when the PC lets go of its input.
 * It writes one JSON object a line, and a line "ART id base64" before the first object that names a new picture.
 */
@SuppressLint({"PrivateApi", "BlockedPrivateApi"})
public final class Media {

    private static final String[] PICTURES = {
        MediaMetadata.METADATA_KEY_ART, MediaMetadata.METADATA_KEY_ALBUM_ART, MediaMetadata.METADATA_KEY_DISPLAY_ICON,
    };
    private static final String[] LINKS = {
        MediaMetadata.METADATA_KEY_ART_URI, MediaMetadata.METADATA_KEY_ALBUM_ART_URI, MediaMetadata.METADATA_KEY_DISPLAY_ICON_URI,
    };
    private static final int PICTURE_SIZE = 720;
    private static final long TICK = 500;
    /** Metadata carries the picture, so it is fetched when it changes, and now and then in case that was missed. */
    private static final long REFRESH = 5000;

    private final Context context;
    private final MediaSessionManager sessions;
    private final Handler handler = new Handler(Looper.getMainLooper());
    private final MediaController.Callback changes = new MediaController.Callback() {
        @Override
        public void onMetadataChanged(MediaMetadata metadata) {
            fetched = 0;
            handler.removeCallbacks(tick);
            handler.post(tick);
        }
    };
    private final Runnable tick = this::tick;

    private MediaController current;
    private MediaMetadata metadata;
    private long fetched;
    private String picture = "";
    private String sentPicture = "";
    private String sent = "";

    private Media(Context context) {
        this.context = context;
        sessions = context.getSystemService(MediaSessionManager.class);
    }

    public static void main(String... args) {
        try {
            start();
        } catch (Throwable e) {
            // Android would only write this to its own log, so the PC is told why.
            StringWriter why = new StringWriter();
            e.printStackTrace(new PrintWriter(why));
            System.out.println(why);
            System.out.flush();
            System.exit(1);
        }
    }

    private static void start() throws ReflectiveOperationException {
        Looper.prepareMainLooper();
        Media media = new Media(new ShellContext(systemContext()));
        media.sessions.getActiveSessions(null); // fails here, before READY, when the phone does not allow it
        System.out.println("READY");
        Thread input = new Thread(media::readCommands);
        input.setDaemon(true);
        input.start();
        media.handler.post(media.tick);
        Looper.loop();
    }

    private void tick() {
        try {
            update();
        } catch (RuntimeException | JSONException e) {
            System.err.println("media: " + e);
        }
        System.out.flush();
        handler.removeCallbacks(tick);
        handler.postDelayed(tick, TICK);
    }

    private void update() throws JSONException {
        choose(sessions.getActiveSessions(null));
        JSONObject out = new JSONObject();
        if (current != null) {
            long now = SystemClock.elapsedRealtime();
            if (fetched == 0 || now - fetched > REFRESH) {
                metadata = current.getMetadata();
                fetched = now;
                picture = metadata == null ? "" : sendPicture(metadata);
            }
            PlaybackState state = current.getPlaybackState();
            String title = metadata == null ? null : text(MediaMetadata.METADATA_KEY_TITLE, MediaMetadata.METADATA_KEY_DISPLAY_TITLE);
            if (title != null) {
                String artist = text(MediaMetadata.METADATA_KEY_ARTIST, MediaMetadata.METADATA_KEY_ALBUM_ARTIST, MediaMetadata.METADATA_KEY_DISPLAY_SUBTITLE);
                out.put("title", title);
                out.put("artist", artist == null ? "" : artist);
                out.put("app", current.getPackageName());
                out.put("playing", isPlaying(state));
                out.put("dur", Math.max(0, metadata.getLong(MediaMetadata.METADATA_KEY_DURATION)));
                out.put("at", position(state, now));
                out.put("seek", state != null && (state.getActions() & PlaybackState.ACTION_SEEK_TO) != 0);
                out.put("art", picture);
            }
        }
        String line = out.toString();
        if (!line.equals(sent)) {
            sent = line;
            System.out.println(line);
        }
    }

    /** The session that plays, or else the one already shown, or else the phone's first. */
    private void choose(List<MediaController> all) {
        MediaController best = null;
        for (MediaController c : all) {
            boolean same = current != null && c.getSessionToken().equals(current.getSessionToken());
            if (isPlaying(c.getPlaybackState())) {
                best = c;
                break;
            }
            if (best == null || same) {
                best = c;
            }
        }
        if (best != null && current != null && best.getSessionToken().equals(current.getSessionToken())) {
            return;
        }
        if (current != null) {
            current.unregisterCallback(changes);
        }
        current = best == null ? null : new MediaController(context, best.getSessionToken());
        metadata = null;
        fetched = 0;
        if (current != null) {
            current.registerCallback(changes, handler);
        }
    }

    private static boolean isPlaying(PlaybackState state) {
        return state != null && (state.getState() == PlaybackState.STATE_PLAYING || state.getState() == PlaybackState.STATE_BUFFERING);
    }

    private static long position(PlaybackState state, long now) {
        if (state == null) {
            return 0;
        }
        long at = state.getPosition();
        if (state.getState() == PlaybackState.STATE_PLAYING && state.getLastPositionUpdateTime() > 0) {
            at += (long) ((now - state.getLastPositionUpdateTime()) * state.getPlaybackSpeed());
        }
        return Math.max(0, at);
    }

    private String text(String... keys) {
        for (String key : keys) {
            CharSequence value = metadata.getText(key);
            if (value != null && value.length() > 0) {
                return value.toString();
            }
        }
        return null;
    }

    /** Sends the picture if it is a new one. Returns its id, or its web address when the app gives only that. */
    private String sendPicture(MediaMetadata from) {
        for (String key : PICTURES) {
            Bitmap bitmap = from.getBitmap(key);
            if (bitmap == null) {
                continue;
            }
            if (bitmap.getConfig() == Bitmap.Config.HARDWARE) {
                bitmap = bitmap.copy(Bitmap.Config.ARGB_8888, false);
            }
            float scale = (float) PICTURE_SIZE / Math.max(bitmap.getWidth(), bitmap.getHeight());
            if (scale < 1) {
                int width = Math.max(1, Math.round(bitmap.getWidth() * scale));
                int height = Math.max(1, Math.round(bitmap.getHeight() * scale));
                bitmap = Bitmap.createScaledBitmap(bitmap, width, height, true);
            }
            ByteArrayOutputStream jpeg = new ByteArrayOutputStream();
            bitmap.compress(Bitmap.CompressFormat.JPEG, 90, jpeg);
            CRC32 crc = new CRC32();
            crc.update(jpeg.toByteArray());
            String id = Long.toHexString(crc.getValue());
            if (!id.equals(sentPicture)) {
                sentPicture = id;
                System.out.println("ART " + id + " " + Base64.encodeToString(jpeg.toByteArray(), Base64.NO_WRAP));
            }
            return id;
        }
        for (String key : LINKS) {
            String link = from.getString(key);
            if (link != null && link.startsWith("https://")) {
                return link;
            }
        }
        return "";
    }

    private void readCommands() {
        try (BufferedReader in = new BufferedReader(new InputStreamReader(System.in))) {
            for (String line = in.readLine(); line != null; line = in.readLine()) {
                String command = line.trim();
                handler.post(() -> run(command));
            }
        } catch (IOException e) {
            // the PC has gone: end below
        }
        System.exit(0);
    }

    private void run(String command) {
        if (current == null) {
            return;
        }
        try {
            MediaController.TransportControls controls = current.getTransportControls();
            if (command.equals("play")) {
                controls.play();
            } else if (command.equals("pause")) {
                controls.pause();
            } else if (command.equals("next")) {
                controls.skipToNext();
            } else if (command.equals("previous")) {
                controls.skipToPrevious();
            } else if (command.startsWith("seek ")) {
                controls.seekTo(Long.parseLong(command.substring(5)));
            }
        } catch (RuntimeException e) {
            System.err.println("media: " + command + ": " + e);
        }
        handler.postDelayed(tick, 100);
    }

    /** The way scrcpy (Apache-2.0, Workarounds.java) gets a context in a process that is not an app. */
    private static Context systemContext() throws ReflectiveOperationException {
        Class<?> type = Class.forName("android.app.ActivityThread");
        Constructor<?> constructor = type.getDeclaredConstructor();
        constructor.setAccessible(true);
        Object thread = constructor.newInstance();
        Field instance = type.getDeclaredField("sCurrentActivityThread");
        instance.setAccessible(true);
        instance.set(null, thread);
        Field system = type.getDeclaredField("mSystemThread");
        system.setAccessible(true);
        system.setBoolean(thread, true);
        try {
            // Some Samsung phones need this one.
            Constructor<?> configuration = Class.forName("android.app.ConfigurationController")
                    .getDeclaredConstructor(Class.forName("android.app.ActivityThreadInternal"));
            configuration.setAccessible(true);
            Field field = type.getDeclaredField("mConfigurationController");
            field.setAccessible(true);
            field.set(thread, configuration.newInstance(thread));
        } catch (ReflectiveOperationException e) {
            System.err.println("media: no configuration: " + e);
        }
        Context context = (Context) type.getDeclaredMethod("getSystemContext").invoke(thread);
        prepareMediaServices(type);
        return context;
    }

    /** An app's process does this as it starts. Without it, asking for the media sessions fails. */
    private static void prepareMediaServices(Class<?> activityThread) throws ReflectiveOperationException {
        try {
            Method all = activityThread.getDeclaredMethod("initializeMainlineModules");
            all.setAccessible(true);
            all.invoke(null);
        } catch (ReflectiveOperationException e) {
            System.err.println("media: services one by one: " + e);
        }
        Class<?> manager = Class.forName("android.media.MediaServiceManager");
        for (String name : new String[] {"android.media.MediaFrameworkPlatformInitializer", "android.media.MediaFrameworkInitializer"}) {
            try {
                Class<?> type = Class.forName(name);
                if (type.getMethod("getMediaServiceManager").invoke(null) == null) {
                    type.getMethod("setMediaServiceManager", manager).invoke(null, manager.getConstructor().newInstance());
                }
            } catch (ReflectiveOperationException e) {
                System.err.println("media: " + name + ": " + e);
            }
        }
    }

    /** Names the caller as adb's own package, which is what its user id belongs to. */
    private static final class ShellContext extends ContextWrapper {
        ShellContext(Context base) {
            super(base);
        }

        @Override
        public String getPackageName() {
            return "com.android.shell";
        }

        @Override
        public String getOpPackageName() {
            return "com.android.shell";
        }

        @Override
        public Context getApplicationContext() {
            return this;
        }
    }
}
