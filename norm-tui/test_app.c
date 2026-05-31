#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
#include <signal.h>

volatile int health = 100;
volatile int ammo = 30;
volatile float speed = 1.0f;

int main() {
    printf("=== memscan Test App ===\n");
    printf("PID: %d\n", getpid());
    printf("\n");
    printf("Variables:\n");
    printf("  health (int)  = %d  address: %p\n", health, (void*)&health);
    printf("  ammo   (int)  = %d  address: %p\n", ammo, (void*)&ammo);
    printf("  speed  (float)= %.1f  address: %p\n", speed, (void*)&speed);
    printf("\n");
    printf("Keys:\n");
    printf("  h + Enter  = health -= 5\n");
    printf("  H + Enter  = health += 5\n");
    printf("  a + Enter  = ammo   -= 1\n");
    printf("  A + Enter  = ammo   += 1\n");
    printf("  s + Enter  = speed  -= 0.5\n");
    printf("  S + Enter  = speed  += 0.5\n");
    printf("  t + Enter  = toggle  (random value change)\n");
    printf("  p + Enter  = print current values\n");
    printf("  q + Enter  = quit\n");
    printf("\n");

    char buf[16];
    while (1) {
        printf("> ");
        fflush(stdout);
        if (!fgets(buf, sizeof(buf), stdin)) break;

        switch (buf[0]) {
            case 'h': health -= 5; break;
            case 'H': health += 5; break;
            case 'a': ammo  -= 1; break;
            case 'A': ammo  += 1; break;
            case 's': speed -= 0.5f; break;
            case 'S': speed += 0.5f; break;
            case 't': health = rand() % 200; break;
            case 'p':
                printf("  health=%d  ammo=%d  speed=%.1f\n", health, ammo, speed);
                break;
            case 'q': return 0;
            default: break;
        }
    }
    return 0;
}
