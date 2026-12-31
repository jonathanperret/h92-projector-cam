/* What the engine can do and this port does not: cheats, and the adapters that joined consoles. */
#include "common.h"

u32 cheat_master_hook = ~0U;
void process_cheats(void) {}

u32 netplay_num_clients = 0, netplay_client_id = 0;
u32 gbp_transfer(u32 value) { return value; }
void gbp_reset(void) {}
u32 gbp_get_state(void) { return 0; }
void gbp_set_state(u32 value) {}
void rfu_reset(void) {}
bool rfu_update(unsigned cycles) { return false; }
u32 rfu_transfer(u32 value) { return value; }
u32 rfu_next_event(void) { return ~0U; }
void serialproto_reset(void) {}
void serialpoke_master_send(void) {}
bool serialpoke_update(unsigned cycles) { return false; }
void serialaw_master_send(void) {}
bool serialaw_update(unsigned cycles) { return false; }
void link_sio_reset(void) {}
cpu_alert_type link_sio_write_siocnt(u16 value) { return CPU_ALERT_NONE; }
cpu_alert_type link_sio_write_rcnt(u16 value) { return CPU_ALERT_NONE; }
u32 link_sio_next_event(void) { return ~0U; }
bool link_sio_update(unsigned cycles) { return false; }

/* A state has a place for it. The port takes all sound that there is, so it has no fraction to keep. */
float audio_samples_accumulator;
