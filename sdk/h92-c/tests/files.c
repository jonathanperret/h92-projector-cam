/* The memory card from C. sdk/tests/tests/c.rs made the card, and looks at it afterwards. */
#include <assert.h>
#include <h92.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static bool show(const h92_card_entry *e, void *data) {
    printf("entry %s %u %d\n", e->name, (unsigned)e->size, e->is_folder);
    /* The card can be used from here */
    assert(!h92_card_look("Folder", NULL));
    return ++*(int *)data < 2;
}

int main(void) {
    char *text;
    size_t size;
    assert(!h92_card_mount() && h92_card_is_present());
    assert(!h92_card_load("folder/A long name, with é.txt", (void **)&text, &size));
    printf("text: %s, %u\n", text, (unsigned)size);
    free(text);
    int e = h92_card_load("nothing", (void **)&text, &size);
    assert(e == H92_NOT_FOUND && !text && !size);
    printf("nothing: %s\n", h92_card_text(e));
    int n = 0;
    assert(!h92_card_list("", show, &n) && n == 2);
    h92_card_entry entry;
    assert(!h92_card_look("FOLDER/big.bin", &entry) && !entry.is_folder && !strcmp(entry.name, "big.bin"));

    h92_file *from, *to, *other;
    assert(!h92_file_open(&from, "Folder/big.bin", H92_READ) && h92_file_size(from) == entry.size);
    assert(!h92_card_create_folder("New") && h92_card_create_folder("New") == H92_EXISTS);
    assert(!h92_file_open(&to, "New/copy.bin", H92_REPLACE));
    assert(h92_file_open(&other, "New/copy.bin", H92_READ) == H92_IN_USE && !other);
    static uint8_t block[30001];
    ptrdiff_t got;
    while ((got = h92_file_read(from, block, sizeof block)) > 0) assert(!h92_file_write(to, block, (size_t)got));
    assert(!got && h92_file_position(from) == entry.size);
    assert(!h92_file_flush(to) && !h92_file_close(to) && !h92_file_close(from));
    assert(!h92_card_save("New/note", "one", 3) && !h92_card_append("New/note", ", two", 5));
    assert(!h92_file_open(&to, "New/note", H92_EDIT) && !h92_file_seek(to, 5) && !h92_file_write(to, "T", 1));
    assert(!h92_file_close(to) && !h92_card_rename("New/note", "New/Note 2.txt"));
    assert(!h92_card_delete("Folder/old.txt") && h92_card_delete("Folder") == H92_DENIED);
    assert(!h92_card_save("empty", NULL, 0));

    uint8_t number[16];
    assert(h92_unique_number(number) && h92_flash(&size) && size == 8 << 20);
    bool on = h92_interrupts_off();
    assert(on && !h92_interrupts_off());
    h92_interrupts_restore(false);
    h92_interrupts_restore(on);
    assert(h92_interrupts_off());
    h92_interrupts_restore(true);
    puts("take it out");
    while (h92_card_is_present()) {}
    assert(h92_card_load("New/Note 2.txt", (void **)&text, &size) == H92_NO_CARD);
    puts("all is well");
    for (;;) h92_sleep_ms(100);
}
