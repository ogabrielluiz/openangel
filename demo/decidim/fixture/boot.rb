require "decidim"
require "rake"

class Square < Rails::Application
  config.root = __dir__
  config.load_defaults 8.1
  config.eager_load = false
  config.enable_reloading = false
  config.active_job.queue_adapter = :test
  config.action_mailer.delivery_method = :test
  config.active_storage.service = :local
  config.active_storage.service_configurations = { "local" => { service: "Disk", root: "/tmp/storage" } }
  config.secret_key_base = SecureRandom.hex(64)
end

class ApplicationRecord < ActiveRecord::Base
  primary_abstract_class
end

class DecidimController < ActionController::Base
end

Rails.application.initialize!
Rails.application.load_tasks
ENV["VERBOSE"] = "false"
%w[decidim:choose_target_plugins railties:install:migrations db:migrate].each do |task|
  Rake::Task[task].invoke
end
ActiveRecord::Base.descendants.each(&:reset_column_information)
