#include <arpa/inet.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

int main(int argc, char **argv) {
    if (argc < 2) return 2;
    if (!strcmp(argv[1], "baseline")) {
        puts("baseline-ok");
        return 0;
    }
    if (argc != 3) return 2;
    if (!strcmp(argv[1], "read")) {
        FILE *f = fopen(argv[2], "r");
        if (!f) { printf("errno=%d %s\n", errno, strerror(errno)); return 1; }
        char data[32];
        if (!fgets(data, sizeof data, f)) { fclose(f); return 2; }
        fclose(f);
        printf("read=%s", data);
        return 0;
    }
    if (!strcmp(argv[1], "network")) {
        int fd = socket(AF_INET, SOCK_STREAM, 0);
        if (fd < 0) { printf("errno=%d %s\n", errno, strerror(errno)); return 1; }
        struct sockaddr_in addr = {0};
        addr.sin_family = AF_INET;
        addr.sin_port = htons((unsigned short)strtoul(argv[2], NULL, 10));
        addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
        if (connect(fd, (struct sockaddr *)&addr, sizeof addr) != 0) {
            printf("errno=%d %s\n", errno, strerror(errno));
            close(fd);
            return 1;
        }
        close(fd);
        puts("connected");
        return 0;
    }
    return 2;
}
