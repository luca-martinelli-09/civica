<script lang="ts">
	import { ApiError, type Schemas } from '#lib/api.js';
	import PayOptions from '#lib/components/app/pay-options.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import { isOnline } from '#lib/booking.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/** «Come vuoi pagare»: tutti i metodi attivi per il dovuto, insieme. */
	type Options = Schemas['PaymentOptions'];
	type Start = (method: string) => Promise<void>;

	let open = $state(false);
	let options = $state<Options | null>(null);
	let start: Start;
	let busy = $state(false);
	let error = $state<string | null>(null);

	/** Con un solo metodo, online, e niente da leggere si va dritti alla pagina del pagamento. */
	export async function ask(o: Options, begin: Start) {
		if (o.methods.length === 1 && isOnline(o.methods[0]) && !o.instructions)
			return begin(o.methods[0]);
		options = o;
		start = begin;
		error = null;
		busy = false;
		open = true;
	}

	async function pay(method: string) {
		busy = true;
		error = null;
		try {
			await start(method);
		} catch (e) {
			error =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' · ')
					: m.error_internal();
			busy = false;
		}
	}
</script>

<Dialog.Root bind:open>
	<Dialog.Content class="max-h-[90dvh] overflow-y-auto">
		<Dialog.Header>
			<Dialog.Title>{m.pay_how_title()}</Dialog.Title>
			<Dialog.Description>
				{m.pay_total({ amount: money(options?.amount_cents ?? 0) })}
			</Dialog.Description>
		</Dialog.Header>
		{#if options}<PayOptions {options} onpay={pay} {busy} />{/if}
		{#if error}<ErrorAlert message={error} />{/if}
	</Dialog.Content>
</Dialog.Root>
