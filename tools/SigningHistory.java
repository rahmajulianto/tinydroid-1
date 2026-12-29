import com.android.apksig.ApkVerifier;
import java.io.*;
import java.util.Base64;

/** Preserve verified APK rotations in the read-only Android 11 image. */
class SigningHistory {
    public static void main(String[] args) throws Exception {
        for (String path : args) {
            var result = new ApkVerifier.Builder(new File(path)).setMinCheckedPlatformVersion(30)
                    .setMaxCheckedPlatformVersion(30).build().verify();
            if (!result.isVerified()) throw new SecurityException(path + ": " + result.getAllErrors());
            var lineage = result.getSigningCertificateLineage();
            if (lineage == null || lineage.size() < 2) continue;
            var certs = lineage.getCertificatesInLineage();
            var signers = result.getSignerCertificates();
            if (signers.size() != 1 || !signers.get(0).equals(certs.get(certs.size() - 1)))
                throw new SecurityException("Inconsistent signing history: " + path);
            try (var out = new DataOutputStream(new FileOutputStream(path + ".lineage"))) {
                out.writeInt(certs.size());
                for (var cert : certs) {
                    var c = lineage.getSignerCapabilities(cert);
                    // Android 11 PackageParser.SigningDetails.CertCapabilities
                    out.writeInt((c.hasInstalledData() ? 1 : 0) | (c.hasSharedUid() ? 2 : 0) |
                            (c.hasPermission() ? 4 : 0) | (c.hasRollback() ? 8 : 0) | (c.hasAuth() ? 16 : 0));
                    out.writeUTF(Base64.getEncoder().encodeToString(cert.getEncoded()));
                }
            }
        }
    }
}
