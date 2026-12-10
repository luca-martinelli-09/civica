<script lang="ts">
	import { beforeNavigate, goto } from '$app/navigation';
	import LeaveGuard from '#lib/components/app/leave-guard.svelte';

	/** In una pagina di modifica: con modifiche non salvate, chiede prima di cambiare pagina. */
	let { dirty = $bindable(false) }: { dirty?: boolean } = $props();

	let asking = $state(false);
	let leaveTo: URL | null = null;

	beforeNavigate(({ cancel, to, willUnload }) => {
		if (!dirty) return;
		cancel();
		// chiudendo la scheda del browser la domanda la fa il browser
		if (willUnload || !to) return;
		leaveTo = to.url;
		asking = true;
	});

	function leave() {
		dirty = false;
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo scelto da chi naviga
		if (leaveTo) goto(leaveTo);
	}
</script>

<LeaveGuard bind:open={asking} onleave={leave} />
