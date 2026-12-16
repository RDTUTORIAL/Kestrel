CFLAGS = -std=gnu11 -O1 -g -Wall -Wextra -Werror -I../driver

test_encode: test_encode.c ../driver/encode.c ../driver/encode.h
	$(CC) $(CFLAGS) -o $@ test_encode.c ../driver/encode.c

check: test_encode
	./test_encode

clean:
	rm -f test_encode

.PHONY: check clean
