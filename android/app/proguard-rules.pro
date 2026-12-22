# Fungsi JNI di mesin Rust dicari lewat nama kelas dan metode ini.
-keep class site.bftx.musik.Native { *; }

# Nama semua kelas dipendekkan ke satu paket.
-repackageclasses

# Pemeriksaan null yang disisipkan Kotlin untuk pemanggil dari Java, beserta nama-nama parameternya.
-assumenosideeffects class kotlin.jvm.internal.Intrinsics {
    static void checkNotNullParameter(java.lang.Object, java.lang.String);
    static void checkNotNullExpressionValue(java.lang.Object, java.lang.String);
    static void checkParameterIsNotNull(java.lang.Object, java.lang.String);
    static void checkExpressionValueIsNotNull(java.lang.Object, java.lang.String);
}

# Penanda untuk alat perekam Compose, beserta nama-nama fungsinya.
-assumenosideeffects public class androidx.compose.runtime.ComposerKt {
    boolean isTraceInProgress();
    void traceEventStart(int, int, int, java.lang.String);
    void traceEventStart(int, java.lang.String);
    void traceEventEnd();
}
