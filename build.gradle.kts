plugins {
    kotlin("jvm") version "2.1.21"
    application
}

repositories { mavenCentral() }
dependencies {
    implementation("org.commonmark:commonmark:0.24.0")
    implementation("com.google.code.gson:gson:2.11.0")
    implementation("net.java.dev.jna:jna:5.16.0")
    testImplementation("org.junit.jupiter:junit-jupiter:5.11.4")
    testRuntimeOnly("org.junit.platform:junit-platform-launcher:1.11.4")
}

kotlin { jvmToolchain(21) }
application {
    mainClass.set("forma.MainKt")
    applicationDefaultJvmArgs = listOf("-Dfile.encoding=UTF-8")
}
tasks.test { useJUnitPlatform() }
