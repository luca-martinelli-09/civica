// node --test src/lib/local-path.test.ts (npm run test:unit)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { localPath } from './local-path.ts';

const origin = 'https://ente.esempio.it';

test('i percorsi del sito restano', () => {
	assert.equal(localPath('/persone?cerca=a#x', origin), '/persone?cerca=a#x');
	assert.equal(localPath('/oauth/authorize?client_id=1', origin), '/oauth/authorize?client_id=1');
});

test('gli altri siti no', () => {
	assert.equal(localPath('//altro.it', origin), null);
	assert.equal(localPath('/\\altro.it', origin), null);
	assert.equal(localPath('/\t/altro.it', origin), null);
	assert.equal(localPath('/\n/altro.it', origin), null);
	assert.equal(localPath('https://altro.it', origin), null);
	assert.equal(localPath('javascript:alert(1)', origin), null);
	assert.equal(localPath(null, origin), null);
});
