// Starts Java for a server on this phone. Android only runs programs that came with the app, so this
// is the program, and the Java that was downloaded is loaded into it as a library. JAVA_HOME says
// where that is; everything else works as it does with the usual `java`.
#include <dlfcn.h>
#include <limits.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/prctl.h>
#include <unistd.h>

typedef int (*Launch)(int argc, char **argv, int jargc, const char **jargv, int appclassc, const char **appclassv,
                      const char *fullversion, const char *dotversion, const char *pname, const char *lname,
                      unsigned char javaargs, unsigned char cpwildcard, unsigned char javaw, int ergo);

int main(int argc, char **argv) {
    // If Wisp goes, the server saves its world and goes too, rather than running on with nobody to stop it.
    pid_t wisp = getppid();
    prctl(PR_SET_PDEATHSIG, SIGTERM);
    if (getppid() != wisp) return 122;

    const char *home = getenv("JAVA_HOME");
    const char *room = getenv("TMPDIR");
    char path[PATH_MAX], temporary[PATH_MAX + 32];
    if (!home || snprintf(path, sizeof path, "%s/lib/libjli.so", home) >= (int)sizeof path) {
        fprintf(stderr, "Wisp doesn't know where Java is.\n");
        return 120;
    }
    void *java = dlopen(path, RTLD_NOW | RTLD_GLOBAL);
    Launch launch = java ? (Launch)dlsym(java, "JLI_Launch") : NULL;
    if (!launch) {
        fprintf(stderr, "Java couldn't be loaded: %s\n", dlerror());
        return 121;
    }

    // Some phones' chips claim vector instructions (SVE) they stumble over, and Android has no /tmp.
    const char *own[] = {argv[0], "-XX:UseSVE=0", temporary};
    int more = 2;
    if (room) {
        snprintf(temporary, sizeof temporary, "-Djava.io.tmpdir=%s", room);
        more = 3;
    }
    char **all = calloc(argc + 3, sizeof *all);
    if (!all) return 123;
    for (int i = 0; i < more; i++) all[i] = (char *)own[i];
    for (int i = 1; i < argc; i++) all[more + i - 1] = argv[i];
    return launch(argc + more - 1, all, 0, NULL, 0, NULL, "", "", "java", "java", 0, 1, 0, 0);
}
