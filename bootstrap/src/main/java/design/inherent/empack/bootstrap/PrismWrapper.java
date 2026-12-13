package design.inherent.empack.bootstrap;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InterruptedIOException;
import java.nio.ByteBuffer;
import java.nio.channels.FileChannel;
import java.nio.channels.SeekableByteChannel;
import java.nio.charset.CodingErrorAction;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.nio.file.StandardOpenOption;
import java.nio.file.attribute.AclFileAttributeView;
import java.nio.file.attribute.BasicFileAttributes;
import java.util.Objects;
import java.util.HashSet;
import java.util.Set;

/** Repairs only the exported wrapper binding; never installs or launches game content. */
final class PrismWrapper {
    private static final int MAX_BYTES = 1024 * 1024;
    private static final String TAIL = " -Dfile.encoding=UTF-8 -jar \"../.empack-tools/empack-bootstrap.jar\""
            + " --invocation-file \"../.empack-tools/launch.json\" --";
    private static final String MACRO = "\"$INST_JAVA\"" + TAIL;

    private PrismWrapper() {}

    static String command(String program) throws IOException {
        String path = program.replace('\\', '/');
        if (!(path.matches("[A-Za-z]:/.*") || path.startsWith("//"))) {
            throw new IOException("Prism did not supply an absolute Windows Java path");
        }
        for (int i = 0; i < path.length(); i++) {
            if (path.charAt(i) == '"' || Character.isISOControl(path.charAt(i))) {
                throw new IOException("Prism's Java path contains an unsupported command character");
            }
        }
        // Prism expands variables before splitting arguments. An empty quoted
        // segment after a dollar prevents a literal path from becoming a macro;
        // its splitter then joins the quoted segments into the same argument.
        return "\"" + path.replace("$", "$\"\"") + "\"" + TAIL;
    }

    static boolean repair(Path directory, String program, boolean windows) throws IOException {
        cancelled();
        BasicFileAttributes parent = Files.readAttributes(directory, BasicFileAttributes.class, LinkOption.NOFOLLOW_LINKS);
        if (!parent.isDirectory() || parent.isSymbolicLink() || !directory.toRealPath().equals(directory)) throw unsupported();
        Path file = directory.resolve("instance.cfg");
        BasicFileAttributes before = attributes(file);
        byte[] bytes = capture(file, before);
        String text;
        try {
            text = StandardCharsets.UTF_8.newDecoder().onMalformedInput(CodingErrorAction.REPORT)
                    .onUnmappableCharacter(CodingErrorAction.REPORT).decode(ByteBuffer.wrap(bytes)).toString();
        } catch (java.nio.charset.CharacterCodingException malformed) {
            throw new IOException("Prism settings are not valid UTF-8; no command was changed", malformed);
        }
        String wanted = windows ? command(program) : MACRO;
        String section = "";
        int count = 0, start = 0, valueStart = -1, valueEnd = -1;
        String actual = null;
        boolean version = false, override = false, general = false;
        boolean prepare = false;
        Set<String> sections = new HashSet<String>();
        while (start < text.length()) {
            int newline = text.indexOf('\n', start);
            int end = newline < 0 ? text.length() : newline;
            if (newline >= 0 && end > start && text.charAt(end - 1) == '\r') end--;
            String line = text.substring(start, end);
            if (start == 0 && line.startsWith("\ufeff")) line = line.substring(1);
            for (int i = 0; i < line.length(); i++) {
                if (Character.isISOControl(line.charAt(i)) && line.charAt(i) != '\t') throw unsupported();
            }
            String trimmed = horizontal(line);
            if (!trimmed.isEmpty() && !trimmed.startsWith(";")) {
                if (trimmed.startsWith("#")) throw unsupported();
                if (trimmed.startsWith("[") && trimmed.endsWith("]")) {
                    section = trimmed.substring(1, trimmed.length() - 1);
                    if (!section.matches("[A-Za-z0-9_]+") || !sections.add(section)) throw unsupported();
                    if (section.equals("General")) {
                        if (general) throw unsupported();
                        general = true;
                    }
                } else {
                    int equals = line.indexOf('=');
                    if (equals < 0) throw unsupported();
                    String key = horizontal(line.substring(0, equals));
                    // QSettings writes nested UI names with backslashes. Keep
                    // those unrelated values verbatim, while refusing aliases
                    // of the authority fields below at any nesting depth.
                    for (String part : key.split("\\\\", -1)) {
                        if (!part.matches("[A-Za-z0-9_]+")) throw unsupported();
                    }
                    String leaf = key.substring(key.lastIndexOf('\\') + 1);
                    String value = horizontal(line.substring(equals + 1));
                    balanced(value);
                    if (leaf.equalsIgnoreCase("WrapperCommand")) {
                        if (!key.equals("WrapperCommand") || !section.equals("General") || ++count != 1) {
                            throw unsupported();
                        }
                        actual = quoted(value);
                        valueStart = start + equals + 1;
                        valueEnd = end;
                    } else if (leaf.equalsIgnoreCase("ConfigVersion")) {
                        if (!key.equals("ConfigVersion") || !section.equals("General") || version
                                || !(value.equals("1.2") || value.equals("1.3"))) throw unsupported();
                        version = true;
                    } else if (leaf.equalsIgnoreCase("OverrideCommands")) {
                        if (!key.equals("OverrideCommands") || !section.equals("General") || override
                                || !value.equals("true")) throw unsupported();
                        override = true;
                    } else if (leaf.equalsIgnoreCase("PreLaunchCommand")) {
                        if (!key.equals("PreLaunchCommand") || !section.equals("General") || prepare) throw unsupported();
                        prepare = true;
                    }
                }
            }
            start = newline < 0 ? text.length() : newline + 1;
        }
        if (count != 1 || !version || !override || !prepare || actual == null) throw unsupported();
        if (actual.equals(wanted)) return false;
        if (!actual.equals(MACRO) && !managedLiteral(actual)) {
            throw new IOException("Prism's wrapper was customized; restore the exported WrapperCommand before preparation");
        }
        String updated = text.substring(0, valueStart) + encode(wanted) + text.substring(valueEnd);
        byte[] replacement = updated.getBytes(StandardCharsets.UTF_8);
        if (replacement.length > MAX_BYTES) throw unsupported();
        cancelled();
        Path temporary = Files.createTempFile(directory, ".empack-prism-", ".tmp");
        boolean moved = false;
        try {
            Files.copy(file, temporary, StandardCopyOption.REPLACE_EXISTING,
                    StandardCopyOption.COPY_ATTRIBUTES, LinkOption.NOFOLLOW_LINKS);
            try (FileChannel output = FileChannel.open(temporary, StandardOpenOption.WRITE,
                    StandardOpenOption.TRUNCATE_EXISTING, LinkOption.NOFOLLOW_LINKS)) {
                ByteBuffer buffer = ByteBuffer.wrap(replacement);
                while (buffer.hasRemaining()) output.write(buffer);
                output.force(true);
            }
            AclFileAttributeView originalAcl = Files.getFileAttributeView(file,
                    AclFileAttributeView.class, LinkOption.NOFOLLOW_LINKS);
            if (originalAcl != null) {
                Files.getFileAttributeView(temporary, AclFileAttributeView.class,
                        LinkOption.NOFOLLOW_LINKS).setAcl(originalAcl.getAcl());
            }
            if (!same(before, attributes(file)) || !java.util.Arrays.equals(bytes, capture(file, before))) {
                throw new IOException("Prism settings changed during preparation; no command was changed");
            }
            BasicFileAttributes currentParent = Files.readAttributes(directory, BasicFileAttributes.class, LinkOption.NOFOLLOW_LINKS);
            if (!currentParent.isDirectory() || currentParent.isSymbolicLink()
                    || !Objects.equals(parent.fileKey(), currentParent.fileKey())
                    || !directory.toRealPath().equals(directory)) {
                throw new IOException("Prism's instance directory changed; no command was changed");
            }
            cancelled();
            try {
                Files.move(temporary, file, StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING);
            } catch (IOException uncertain) {
                throw new IOException("Could not replace Prism's managed Java command; inspect instance.cfg before retrying", uncertain);
            }
            moved = true;
            try {
                if (!java.util.Arrays.equals(replacement, capture(file, attributes(file)))) {
                    throw new IOException("Replacement bytes differ");
                }
            } catch (IOException uncertain) {
                throw new IOException("Prism's command may have changed but could not be verified; inspect instance.cfg before retrying", uncertain);
            }
            return true;
        } finally {
            if (!moved) Files.deleteIfExists(temporary);
        }
    }

    static String encode(String value) {
        return "\"" + value.replace("\\", "\\\\").replace("\"", "\\\"") + "\"";
    }

    private static boolean managedLiteral(String value) {
        if (!value.endsWith(TAIL)) return false;
        String prefix = value.substring(0, value.length() - TAIL.length());
        if (!prefix.startsWith("\"") || !prefix.endsWith("\"")) return false;
        StringBuilder path = new StringBuilder();
        boolean quoted = false, escape = false;
        for (int i = 0; i < prefix.length(); i++) {
            char c = prefix.charAt(i);
            if (escape) { path.append(c); escape = false; }
            else if (quoted && c == '\\') escape = true;
            else if (c == '"') quoted = !quoted;
            else if (quoted) path.append(c);
            else return false;
        }
        return !quoted && !escape && (path.toString().matches("[A-Za-z]:/.*") || path.toString().startsWith("//"));
    }

    private static BasicFileAttributes attributes(Path file) throws IOException {
        BasicFileAttributes value = Files.readAttributes(file, BasicFileAttributes.class, LinkOption.NOFOLLOW_LINKS);
        if (!value.isRegularFile() || value.isSymbolicLink() || value.isOther()
                || value.size() > MAX_BYTES || !file.toRealPath().equals(file)) throw unsupported();
        return value;
    }

    private static byte[] capture(Path file, BasicFileAttributes expected) throws IOException {
        ByteArrayOutputStream result = new ByteArrayOutputStream();
        try (SeekableByteChannel input = Files.newByteChannel(file, StandardOpenOption.READ, LinkOption.NOFOLLOW_LINKS)) {
            ByteBuffer buffer = ByteBuffer.allocate(8192);
            while (input.read(buffer) != -1) {
                cancelled();
                buffer.flip();
                if (buffer.remaining() > MAX_BYTES - result.size()) throw unsupported();
                result.write(buffer.array(), 0, buffer.remaining());
                buffer.clear();
            }
        }
        if (!same(expected, attributes(file))) throw new IOException("Prism settings changed while being read");
        return result.toByteArray();
    }

    private static boolean same(BasicFileAttributes a, BasicFileAttributes b) {
        return Objects.equals(a.fileKey(), b.fileKey()) && a.size() == b.size()
                && a.lastModifiedTime().equals(b.lastModifiedTime());
    }

    private static String horizontal(String value) {
        int start = 0, end = value.length();
        while (start < end && (value.charAt(start) == ' ' || value.charAt(start) == '\t')) start++;
        while (end > start && (value.charAt(end - 1) == ' ' || value.charAt(end - 1) == '\t')) end--;
        return value.substring(start, end);
    }

    private static void balanced(String value) throws IOException {
        boolean quoted = false, escape = false;
        for (int i = 0; i < value.length(); i++) {
            char c = value.charAt(i);
            if (escape) escape = false;
            else if (c == '\\') escape = true;
            else if (c == '"') quoted = !quoted;
        }
        if (quoted || escape || value.endsWith("\\")) throw unsupported();
    }

    private static String quoted(String value) throws IOException {
        if (!value.startsWith("\"") || !value.endsWith("\"")) throw unsupported();
        StringBuilder out = new StringBuilder();
        for (int i = 1; i < value.length() - 1; i++) {
            char c = value.charAt(i);
            if (c == '"') throw unsupported();
            if (c == '\\') {
                if (++i >= value.length() - 1) throw unsupported();
                c = value.charAt(i);
                if (c != '\\' && c != '"') throw unsupported();
            }
            out.append(c);
        }
        return out.toString();
    }

    private static IOException unsupported() {
        return new IOException("Prism settings are not a supported managed configuration; no command was changed");
    }

    private static void cancelled() throws InterruptedIOException {
        if (Thread.currentThread().isInterrupted()) throw new InterruptedIOException("Prism command preparation interrupted");
    }
}
