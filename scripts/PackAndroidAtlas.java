import java.io.*;
import java.nio.ByteBuffer;
import java.nio.file.*;
import java.util.*;
import java.util.zip.*;

/** Repack the shared DB-IP files for Android without changing any address or city. */
class PackAndroidAtlas {
    static void page(DataOutputStream index, DataOutputStream data, byte[] raw) throws IOException {
        index.writeInt(data.size());
        var buffer = new ByteArrayOutputStream();
        try (var gzip = new GZIPOutputStream(buffer) {{ def.setLevel(9); }}) {
            gzip.write(raw);
        }
        buffer.writeTo(data);
    }

    public static void main(String[] args) throws IOException {
        Path src = Path.of(args[0]), dest = Files.createDirectories(Path.of(args[1]));
        var places = ByteBuffer.wrap(Files.readAllBytes(src.resolve("places.bin")));
        var ids = new HashMap<Integer, Integer>();
        try (var index = new DataOutputStream(Files.newOutputStream(dest.resolve("places.idx")));
             var data = new DataOutputStream(Files.newOutputStream(dest.resolve("places.bin")))) {
            while (places.hasRemaining()) {
                int start = places.position();
                for (int i = 0; i < 1024 && places.hasRemaining(); i++) {
                    ids.put(places.position(), ids.size());
                    int size = Short.toUnsignedInt(places.getShort());
                    places.position(places.position() + size);
                }
                page(index, data, Arrays.copyOfRange(places.array(), start, places.position()));
            }
        }
        if (ids.size() > 0x1000000) throw new IOException("Too many places");
        var old = ByteBuffer.wrap(Files.readAllBytes(src.resolve("cities.idx")));
        byte[] source = Files.readAllBytes(src.resolve("cities.bin"));
        try (var index = new DataOutputStream(Files.newOutputStream(dest.resolve("cities.idx")));
             var data = new DataOutputStream(Files.newOutputStream(dest.resolve("cities.bin")))) {
            while (old.hasRemaining()) {
                byte[] key = new byte[17];
                old.get(key);
                index.write(key);
                int offset = old.getInt();
                try (var in = new DataInputStream(new GZIPInputStream(
                        new ByteArrayInputStream(source, offset, source.length - offset)))) {
                    int count = in.readUnsignedShort();
                    byte[] previous = new byte[17], current = new byte[17];
                    var raw = new ByteArrayOutputStream();
                    var out = new DataOutputStream(raw);
                    out.writeShort(count);
                    for (int i = 0; i < count; i++) {
                        in.readFully(current);
                        int prefix = Arrays.mismatch(previous, current);
                        if (prefix < 0 || (i == 0 && !Arrays.equals(key, current))) throw new IOException("Bad index");
                        int end = 17;
                        while (end > prefix && current[end - 1] == 0) end--;
                        out.writeByte(prefix);
                        out.writeByte(end - prefix);
                        out.write(current, prefix, end - prefix);
                        byte[] swap = previous; previous = current; current = swap;
                    }
                    // Store each byte plane together so repeated high bytes compress well.
                    byte[] refs = new byte[3 * count];
                    for (int i = 0; i < count; i++) {
                        int id = ids.get(in.readInt());
                        refs[i] = (byte)(id >>> 16);
                        refs[i + count] = (byte)(id >>> 8);
                        refs[i + count * 2] = (byte)id;
                    }
                    out.write(refs);
                    page(index, data, raw.toByteArray());
                }
            }
        }
    }
}
