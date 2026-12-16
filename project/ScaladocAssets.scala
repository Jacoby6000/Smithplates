import sbt._

import java.nio.charset.StandardCharsets
import java.security.MessageDigest
import scala.util.matching.Regex

object ScaladocAssets {
  // Pin the exact static-scaladoc-assets commit, even for snapshots.
  val revision = "999014fbaccd9c10344d5315aba5aec7017f14ed"
  val baseUrl = s"https://cdn.jsdelivr.net/gh/Jacoby6000/Smithplates@$revision/3.3.9/"
  val fingerprint = "fe14ede96659c92c2fe1e199e21b63748b5bae3d23009fae9c365510e95d0f00"
  val localScripts = Set("scripts/searchData.js", "scripts/data.js", "scripts/scastieConfiguration.js")
  val reference = """\b(src|href)="(?:\.\./)*([^"]+)"""".r

  def shared(path: String): Boolean =
    path == "favicon.ico" || path.startsWith("images/") || path.startsWith("styles/") ||
      path.startsWith("hljs/") || (path.startsWith("scripts/") && !localScripts(path))

  def digest(assets: Seq[(File, String)]): String = {
    val hash = MessageDigest.getInstance("SHA-256")
    assets.sortBy(_._2).foreach { case (file, path) =>
      hash.update(path.getBytes(StandardCharsets.UTF_8))
      hash.update(MessageDigest.getInstance("SHA-256").digest(IO.readBytes(file)))
    }
    hash.digest().map(b => f"$b%02x").mkString
  }

  def packagePages(mappings: Seq[(File, String)], output: File, log: Logger): Seq[(File, String)] = {
    val (assets, local) = mappings.partition(entry => shared(entry._2))
    val files = assets.filter(_._1.isFile)
    // A new Scaladoc version must not silently load an incompatible frontend.
    val actual = digest(files)
    if (actual != fingerprint) {
      log.warn(s"Unknown Scaladoc assets ($actual); keeping local copies in the Javadoc JAR.")
      mappings
    } else {
      val paths = files.map(_._2).toSet
      local.map {
        case (page, path) if path.endsWith(".html") =>
          val html = reference.replaceAllIn(IO.read(page), m => {
            val asset = m.group(2)
            val url = if (paths(asset)) s"""${m.group(1)}="$baseUrl$asset"""" else m.matched
            Regex.quoteReplacement(url)
          })
          val packaged = output / path
          IO.write(packaged, html)
          packaged -> path
        case entry => entry
      }
    }
  }
}
