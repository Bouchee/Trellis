// Release tooling only. The native updater verifies the exact manifest bytes.
import { createPrivateKey, createPublicKey, sign, verify } from "node:crypto";
import { readFileSync } from "node:fs";

const expected = process.env.TRELLIS_RELEASE_PUBLIC_KEY;
if (!/^[a-f0-9]{64}$/.test(expected ?? "")) throw Error("Missing pinned Ed25519 public key");
const key = createPrivateKey(process.env.TRELLIS_RELEASE_PRIVATE_KEY);
const pub = createPublicKey(key);
if (pub.asymmetricKeyType !== "ed25519" ||
    Buffer.from(pub.export({format:"jwk"}).x, "base64url").toString("hex") !== expected) {
  throw Error("Unexpected release key");
}
const data = readFileSync(0);
const signature = sign(null, data, key);
if (!verify(null, data, pub, signature)) throw Error("Release signature failed verification");
process.stdout.write(signature.toString("hex"));
