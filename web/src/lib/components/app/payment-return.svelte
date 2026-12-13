<script lang="ts">
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import CircleAlertIcon from '@lucide/svelte/icons/circle-alert';
	import XIcon from '@lucide/svelte/icons/x';
	import { replaceState } from '$app/navigation';
	import { page } from '$app/state';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** L'esito di chi torna dalla pagina del provider (`?pagamento=ok|annullato`). L'incasso lo
	 * conferma il webhook: qui si dice solo com'è andata dal lato di chi paga. */
	const outcome = $derived(page.url.searchParams.get('pagamento'));
	let closed = $state(false);

	function close() {
		closed = true;
		const url = new URL(page.url.href);
		url.searchParams.delete('pagamento');
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- la stessa pagina, senza l'esito
		replaceState(url, page.state);
	}
</script>

{#if !closed && (outcome === 'ok' || outcome === 'annullato')}
	<Alert.Root class="pr-12" role="status">
		{#if outcome === 'ok'}<CircleCheckIcon />{:else}<CircleAlertIcon />{/if}
		<Alert.Title class="line-clamp-none">
			{outcome === 'ok' ? m.payment_back_ok() : m.payment_back_cancelled()}
		</Alert.Title>
		<Alert.Action>
			<Button variant="ghost" size="icon-sm" aria-label={m.close()} onclick={close}>
				<XIcon />
			</Button>
		</Alert.Action>
	</Alert.Root>
{/if}
