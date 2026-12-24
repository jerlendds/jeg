package dev.jeg.mobile;

import java.util.Locale;

final class Problems {
    static boolean socketDenied(Throwable error) {
        for (Throwable cause = error; cause != null; cause = cause.getCause()) {
            String detail = String.valueOf(cause.getMessage()).toLowerCase(Locale.ROOT);
            if ((cause instanceof java.net.SocketException || detail.contains("socket failed:"))
                    && (detail.contains("eperm") || detail.contains("eacces")
                    || detail.contains("operation not permitted") || detail.contains("permission denied")))
                return true;
        }
        return false;
    }

    static String describe(Exception error) {
        if (error instanceof Direct.Failure) return error.getMessage();
        if (socketDenied(error))
            return "Android blocked the network socket. On GrapheneOS, allow Network in Jeg’s app permissions for this profile. If already allowed, check VPN or firewall rules for LAN access.";
        String reason = error.getMessage();
        if (reason == null) reason = error.getClass().getSimpleName();
        String text = reason.toLowerCase(Locale.ROOT);
        if (error instanceof Jegd.Changed) return reason + ". Verify the new key on the Linux host.";
        if (text.contains("invalid privatekey") || text.contains("invalid private key"))
            return "Could not read that SSH key. Choose the private key file, not the .pub file, and check the passphrase.";
        if (text.contains("auth fail") || text.contains("auth cancel"))
            return "SSH sign-in failed. Check the Linux username, password or key passphrase and whether the server accepts that sign-in method.";
        if (text.contains("algorithm negotiation"))
            return "SSH algorithms do not match. Check that the host offers an ECDSA P-256 host key and ecdh-sha2-nistp256.";
        if (text.contains("unknownhost") || text.contains("resolve host"))
            return "Host name could not be resolved. Try the computer’s LAN IP address in Settings.";
        if (text.contains("connection refused") && !text.contains("jegd"))
            return "Connection refused. Check that jegd listen or the selected SSH service is running on this address and port.";
        if (text.contains("timeout") || text.contains("timed out") || text.contains("unreachable") || text.contains("no route"))
            return "Host unreachable. Check Wi-Fi, the LAN address and the configured port, then reconnect.";
        if (text.contains("session is down") || text.contains("session is not opened") || text.contains("socket is closed"))
            return "SSH session ended. Reconnect in Settings and choose your terminal again.";
        if (text.contains("terminal closed") || text.contains("unknown terminal"))
            return "This terminal is no longer running. Choose another one in Sessions.";
        if (text.contains("binary file") || text.contains("input length"))
            return "This file is not UTF-8 text. Choose a source file to review.";
        return reason;
    }
}
