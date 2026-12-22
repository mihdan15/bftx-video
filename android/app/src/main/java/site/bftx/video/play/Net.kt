package site.bftx.video.play

import java.net.Inet4Address
import java.net.InetAddress
import java.net.UnknownHostException
import java.util.concurrent.TimeUnit
import okhttp3.Dns
import okhttp3.OkHttpClient

/** Klien HTTP untuk video dan gambar. */
object Net {
    /**
     * Alamat video dari YouTube terikat ke alamat IP yang memintanya. Mesin Rust meminta lewat IPv4
     * saja, jadi videonya juga diunduh lewat IPv4 saja.
     */
    private val ipv4 = object : Dns {
        override fun lookup(hostname: String): List<InetAddress> =
            Dns.SYSTEM.lookup(hostname).filter { it is Inet4Address }.ifEmpty {
                throw UnknownHostException("$hostname tidak punya alamat IPv4")
            }
    }

    val media: OkHttpClient by lazy {
        OkHttpClient.Builder()
            .dns(ipv4)
            .connectTimeout(10, TimeUnit.SECONDS)
            .readTimeout(15, TimeUnit.SECONDS)
            .build()
    }

    val images: OkHttpClient by lazy { OkHttpClient.Builder().connectTimeout(10, TimeUnit.SECONDS).build() }
}
