// CocoaPods Trunk - Application JavaScript
// Currently minimal - add interactivity as needed

document.addEventListener('DOMContentLoaded', function() {
    // Add confirmation to destructive actions
    document.querySelectorAll('form[data-confirm]').forEach(function(form) {
        form.addEventListener('submit', function(e) {
            if (!confirm(form.dataset.confirm)) {
                e.preventDefault();
            }
        });
    });
});
